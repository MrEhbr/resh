use std::{
    collections::HashMap,
    fs,
    io::ErrorKind,
    path::Path,
    time::{Duration, SystemTime},
};

use anyhow::Result;
use gix::{
    ObjectId, Repository,
    bstr::{BString, ByteSlice},
    diff::{
        blob::{Algorithm, Diff, InternedInput},
        index::Change,
    },
    revision::walk::Sorting,
    status::{Item, UntrackedFiles},
    traverse::commit::simple::CommitTimeOrder,
};
use tracing::{debug, instrument};

/// Length of one [`History::activity`] period: a twelfth of a year.
pub const MONTH: Duration = Duration::from_secs(2_629_800);

/// Object cache size for the history walk.
const OBJECT_CACHE_BYTES: usize = 8 * 1024 * 1024;

/// Commits [`History`] counts at most.
const COMMIT_LIMIT: usize = 5_000;

/// Size of the largest file [`LineChanges`] compares.
const MAX_DIFF_BYTES: u64 = 1024 * 1024;

/// The git repository holding a directory, as of when it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repo {
    /// The checked-out branch; `None` when `HEAD` is detached.
    pub branch: Option<String>,
    /// `None` before the first commit.
    pub head: Option<Head>,
    /// Files changed in the index or the work tree, or untracked; zero in a bare repository.
    pub changed_files: usize,
    pub line_changes: LineChanges,
    pub history: History,
}

/// The commit `HEAD` points to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    /// Abbreviated commit id.
    pub id: String,
    /// Time since it was committed.
    pub age: Duration,
}

/// Lines added and removed from `HEAD` to the work tree, untracked files included. Binary files,
/// symlinks, special files and files over 1 MiB count none; work-tree bytes are
/// compared without git's filters, such as line-ending conversion.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineChanges {
    pub added: usize,
    pub removed: usize,
}

/// The commits reachable from `HEAD`, walked newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    /// Commits walked, at most 5,000.
    pub commits: usize,
    /// Whether the walk reached the first commit.
    pub complete: bool,
    /// Commits per [`MONTH`] over the last twelve, oldest first.
    pub activity: [usize; 12],
}

impl Repo {
    /// The repository holding `dir`; `None` outside one, or when it can't be read.
    #[instrument(level = "debug", name = "repo.read", skip_all)]
    pub fn read(dir: &Path) -> Option<Self> {
        let mut repo = gix::discover(dir).ok()?;
        repo.object_cache_size_if_unset(OBJECT_CACHE_BYTES);
        Self::from_repository(&repo, SystemTime::now())
            .inspect_err(|error| debug!(dir = %dir.display(), error = %error, "repository unreadable"))
            .ok()
    }

    fn from_repository(repo: &Repository, now: SystemTime) -> Result<Self> {
        let now = now.duration_since(SystemTime::UNIX_EPOCH)?;
        let branch = repo.head_name()?.map(|name| name.shorten().to_string());
        let (head, history) = if repo.head()?.is_unborn() {
            (None, History { commits: 0, complete: true, activity: [0; 12] })
        } else {
            let commit = repo.head_commit()?;
            let head = Head { id: commit.id().shorten_or_id().to_string(), age: since(now, commit.time()?.seconds) };
            (Some(head), History::read(repo, commit.id, now, COMMIT_LIMIT)?)
        };
        let Some(workdir) = repo.workdir() else {
            return Ok(Self { branch, head, changed_files: 0, line_changes: LineChanges::default(), history });
        };
        let changes = Self::status(repo)?;
        let line_changes = LineChanges::read(repo, workdir, &changes)?;
        Ok(Self { branch, head, changed_files: changes.len(), line_changes, history })
    }

    /// Each changed or untracked path in the work tree and index, with the path it had in `HEAD`.
    #[instrument(level = "debug", name = "repo.status", skip_all)]
    fn status(repo: &Repository) -> Result<HashMap<BString, BString>> {
        let mut changes = HashMap::new();
        let status = repo.status(gix::progress::Discard)?.untracked_files(UntrackedFiles::Files);
        for item in status.into_iter(None)? {
            match item? {
                Item::TreeIndex(Change::Rewrite { source_location, location, .. }) => {
                    changes.insert(location.into_owned(), source_location.into_owned());
                },
                item => {
                    let location = item.location().to_owned();
                    changes.entry(location.clone()).or_insert(location);
                },
            }
        }
        Ok(changes)
    }
}

impl LineChanges {
    /// Over `changes`, each a work-tree path and the path it had in `HEAD`.
    #[instrument(level = "debug", name = "repo.changes", skip_all)]
    fn read(repo: &Repository, workdir: &Path, changes: &HashMap<BString, BString>) -> Result<Self> {
        let head = if repo.head()?.is_unborn() { None } else { Some(repo.head_tree()?) };
        let mut lines = Self::default();
        for (path, source) in changes {
            let before = match &head {
                Some(tree) => match tree.lookup_entry_by_path(gix::path::from_bstr(source.as_bstr())?)? {
                    Some(entry) if !entry.mode().is_blob() => continue,
                    Some(entry) if repo.find_header(entry.object_id())?.size() > MAX_DIFF_BYTES => continue,
                    Some(entry) => entry.object()?.detach().data,
                    None => Vec::new(),
                },
                None => Vec::new(),
            };
            let file = workdir.join(gix::path::from_bstr(path.as_bstr())?);
            let after = match fs::symlink_metadata(&file) {
                Ok(meta) if meta.is_file() && meta.len() <= MAX_DIFF_BYTES => match fs::read(&file) {
                    Ok(bytes) => bytes,
                    Err(_) => continue,
                },
                Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
                _ => continue,
            };
            if before.contains(&0) || after.contains(&0) {
                continue;
            }
            let diff = Diff::compute(Algorithm::Histogram, &InternedInput::new(before.as_slice(), after.as_slice()));
            lines.added += diff.count_additions() as usize;
            lines.removed += diff.count_removals() as usize;
        }
        Ok(lines)
    }
}

impl History {
    /// From `tip`, stopping after `limit` commits; `now` is the time since the Unix epoch.
    #[instrument(level = "debug", name = "repo.history", skip_all)]
    fn read(repo: &Repository, tip: ObjectId, now: Duration, limit: usize) -> Result<Self> {
        let mut history = Self { commits: 0, complete: true, activity: [0; 12] };
        let walk = repo.rev_walk([tip]).sorting(Sorting::ByCommitTime(CommitTimeOrder::NewestFirst));
        for info in walk.all()? {
            if history.commits == limit {
                history.complete = false;
                break;
            }
            history.commits += 1;
            let Some(time) = info?.commit_time else { continue };
            let months = since(now, time).as_secs() / MONTH.as_secs();
            if let Some(slot) = usize::try_from(months).ok().and_then(|m| 11usize.checked_sub(m)) {
                history.activity[slot] += 1;
            }
        }
        Ok(history)
    }
}

/// Time from `seconds` since the Unix epoch to `now`; zero for times after `now`.
fn since(now: Duration, seconds: i64) -> Duration {
    now.saturating_sub(Duration::from_secs(u64::try_from(seconds).unwrap_or(0)))
}

#[cfg(test)]
mod tests {
    use std::{os::unix::fs::symlink, process::Command};

    use rstest::rstest;

    use super::*;

    const DAY: u64 = 86_400;
    const NOW: u64 = 1_800_000_000;

    /// `git args` in `dir`, ignoring the user's git config, dated `days_ago` days before [`NOW`].
    fn git(dir: &Path, days_ago: u64, args: &[&str]) -> String {
        let date = format!("@{} +0000", NOW - days_ago * DAY);
        let output = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8(output.stdout).unwrap()
    }

    fn open(dir: &Path) -> Repository {
        gix::open::Options::isolated().discover(dir).unwrap()
    }

    fn read(dir: &Path) -> Repo {
        Repo::from_repository(&open(dir), SystemTime::UNIX_EPOCH + Duration::from_secs(NOW)).unwrap()
    }

    /// A repository on `trunk` whose one commit, two days old, holds `f` with three lines.
    fn committed() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), 0, &["init", "-q", "-b", "trunk"]);
        fs::write(dir.path().join("f"), "1\n2\n3\n").unwrap();
        git(dir.path(), 2, &["add", "f"]);
        git(dir.path(), 2, &["commit", "-q", "-m", "c"]);
        dir
    }

    #[test]
    fn a_repository_has_its_branch_head_and_monthly_activity() {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), 0, &["init", "-q", "-b", "trunk"]);
        for days_ago in [400, 40, 35, 2] {
            git(dir.path(), days_ago, &["commit", "-q", "--allow-empty", "-m", "c"]);
        }
        fs::create_dir(dir.path().join("sub")).unwrap();

        let repo = read(&dir.path().join("sub"));

        let id = git(dir.path(), 0, &["rev-parse", "--short", "HEAD"]);
        assert_eq!(repo.branch.as_deref(), Some("trunk"));
        assert_eq!(repo.head, Some(Head { id: id.trim().into(), age: Duration::from_secs(2 * DAY) }));
        assert_eq!(
            repo.history,
            History { commits: 4, complete: true, activity: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 1] }
        );
    }

    #[rstest]
    #[case::clean(|_: &Path| {}, 0, (0, 0))]
    #[case::modified(|d: &Path| fs::write(d.join("f"), "1\nX\n3\n4\n").unwrap(), 1, (2, 1))]
    #[case::untracked_in_a_new_directory(
        |d: &Path| {
            fs::create_dir(d.join("sub")).unwrap();
            fs::write(d.join("sub/new"), "a\nb\n").unwrap();
        },
        1,
        (2, 0)
    )]
    #[case::deleted(|d: &Path| fs::remove_file(d.join("f")).unwrap(), 1, (0, 3))]
    #[case::staged_and_unstaged_counted_once(
        |d: &Path| {
            fs::write(d.join("f"), "1\nX\n3\n").unwrap();
            git(d, 0, &["add", "f"]);
            fs::write(d.join("f"), "1\nX\n3\nY\n").unwrap();
        },
        1,
        (2, 1)
    )]
    #[case::renamed(|d: &Path| { git(d, 0, &["mv", "f", "g"]); }, 1, (0, 0))]
    #[case::binary(|d: &Path| fs::write(d.join("bin"), b"\0\x01\n").unwrap(), 1, (0, 0))]
    #[case::too_large(|d: &Path| fs::write(d.join("big"), "a\n".repeat(600_000)).unwrap(), 1, (0, 0))]
    #[case::symlink(|d: &Path| symlink("f", d.join("link")).unwrap(), 1, (0, 0))]
    #[case::special_file(
        |d: &Path| {
            fs::remove_file(d.join("f")).unwrap();
            assert!(Command::new("mkfifo").arg(d.join("f")).status().unwrap().success());
        },
        1,
        (0, 0)
    )]
    fn changes_count_files_and_the_lines_of_regular_text_files(
        #[case] change: fn(&Path),
        #[case] changed_files: usize,
        #[case] (added, removed): (usize, usize),
    ) {
        let dir = committed();
        change(dir.path());

        let repo = read(dir.path());

        assert_eq!((repo.changed_files, repo.line_changes), (changed_files, LineChanges { added, removed }));
    }

    #[test]
    fn a_new_repository_has_no_head_and_counts_new_lines() {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), 0, &["init", "-q", "-b", "trunk"]);
        fs::write(dir.path().join("a"), "x\n").unwrap();

        let repo = read(dir.path());

        assert_eq!(
            repo,
            Repo {
                branch: Some("trunk".into()),
                head: None,
                changed_files: 1,
                line_changes: LineChanges { added: 1, removed: 0 },
                history: History { commits: 0, complete: true, activity: [0; 12] },
            }
        );
    }

    #[test]
    fn a_detached_head_has_no_branch() {
        let dir = committed();
        git(dir.path(), 0, &["checkout", "-q", "--detach"]);

        assert_eq!(read(dir.path()).branch, None);
    }

    #[test]
    fn a_bare_repository_keeps_its_branch_and_history() {
        let dir = committed();
        let bare = tempfile::tempdir().unwrap();
        git(bare.path(), 0, &["clone", "-q", "--bare", dir.path().to_str().unwrap(), "b.git"]);

        let repo = read(&bare.path().join("b.git"));

        assert_eq!(repo.branch.as_deref(), Some("trunk"));
        assert_eq!((repo.history.commits, repo.changed_files), (1, 0));
    }

    #[test]
    fn history_stops_at_the_limit() {
        let dir = committed();
        git(dir.path(), 1, &["commit", "-q", "--allow-empty", "-m", "c"]);
        let repo = open(dir.path());
        let tip = repo.head_id().unwrap().detach();
        let now = Duration::from_secs(NOW);

        assert!(!History::read(&repo, tip, now, 1).unwrap().complete);
        assert!(History::read(&repo, tip, now, 2).unwrap().complete);
    }

    #[test]
    fn outside_a_repository_there_is_none() {
        let dir = tempfile::tempdir().unwrap();

        assert_eq!(Repo::read(dir.path()), None);
    }
}
