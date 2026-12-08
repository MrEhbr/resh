//! The directories zoxide ranks, read, visited and removed through the [`Zoxide`] client set
//! on this thread, by default [`ZoxideCli`], which runs `zoxide`.

#[cfg(test)]
pub(crate) mod fake;

use std::{
    cell::RefCell,
    ffi::OsStr,
    fmt, io, iter,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
};

use anyhow::{Context, Result, ensure};
use tracing::{debug, instrument, warn};

/// Temporary directories, whose subdirectories are never listed.
const TEMP_DIRS: [&str; 4] = ["/tmp", "/private/tmp", "/var/folders", "/private/var/folders"];

/// The zoxide operations resh uses.
pub trait Zoxide: fmt::Debug {
    /// Directories zoxide ranks, best first.
    fn ranked(&self) -> Result<Vec<PathBuf>>;

    /// Records a visit to `dir`, raising its rank.
    fn add(&self, dir: &Path) -> Result<()>;

    /// Removes `dirs` from the ranking.
    fn remove(&self, dirs: &[&Path]) -> Result<()>;
}

/// [`Zoxide`] through the `zoxide` command on `PATH`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ZoxideCli;

impl Zoxide for ZoxideCli {
    #[instrument(level = "debug", name = "zoxide.query", skip_all)]
    fn ranked(&self) -> Result<Vec<PathBuf>> {
        let list = run(["query", "--list"])?;
        Ok(list.lines().filter(|line| !line.is_empty()).map(PathBuf::from).collect())
    }

    #[instrument(level = "debug", name = "zoxide.add", skip_all)]
    fn add(&self, dir: &Path) -> Result<()> {
        run([OsStr::new("add"), dir.as_os_str()]).map(drop)
    }

    #[instrument(level = "debug", name = "zoxide.remove", skip_all)]
    fn remove(&self, dirs: &[&Path]) -> Result<()> {
        run(iter::once(OsStr::new("remove")).chain(dirs.iter().map(|dir| dir.as_os_str()))).map(drop)
    }
}

thread_local! {
    /// [`ZoxideCli`], or an empty [`FakeZoxide`](fake::FakeZoxide) in tests.
    static CLIENT: RefCell<Rc<dyn Zoxide>> = RefCell::new({
        #[cfg(not(test))]
        let client = Rc::new(ZoxideCli);
        #[cfg(test)]
        let client = Rc::new(fake::FakeZoxide::default());
        client
    });
}

/// Sends this thread's calls to `zoxide` from now on, returning it to read back.
#[cfg(test)]
pub(crate) fn set_client<Z: Zoxide + 'static>(zoxide: Z) -> Rc<Z> {
    let zoxide = Rc::new(zoxide);
    CLIENT.set(zoxide.clone());
    zoxide
}

fn client() -> Rc<dyn Zoxide> {
    CLIENT.with_borrow(Rc::clone)
}

/// Directories zoxide ranks, best first, each one in a git repository replaced by the repository's
/// root: those in one of `include` when any are set, outside temporary directories and `exclude`.
/// Empty when zoxide is unavailable.
pub fn dirs(include: &[PathBuf], exclude: &[PathBuf]) -> Vec<PathBuf> {
    match client().ranked() {
        Ok(dirs) => dirs
            .iter()
            .map(|dir| listed_as(dir))
            .filter(|dir| is_allowed(dir, include, exclude))
            .map(Path::to_path_buf)
            .collect(),
        Err(error) => {
            report(&error, "zoxide unavailable");
            Vec::new()
        },
    }
}

/// Records a visit to `dir`, raising its rank.
pub fn add(dir: &Path) -> Result<()> {
    client().add(dir)
}

/// Removes every directory zoxide ranks that [`dirs`] lists as `dir`.
pub fn remove(dir: &Path) -> Result<()> {
    let client = client();
    let ranked = client.ranked()?;
    let listed: Vec<&Path> = ranked.iter().map(PathBuf::as_path).filter(|ranked| listed_as(ranked) == dir).collect();
    client.remove(&listed)
}

/// Logs `error` from zoxide as `message`: at debug when zoxide is not installed, else as a warning.
pub fn report(error: &anyhow::Error, message: &str) {
    let missing = error.root_cause().downcast_ref::<io::Error>().is_some_and(|e| e.kind() == io::ErrorKind::NotFound);
    if missing {
        debug!(message, "zoxide is not installed");
    } else {
        warn!(error = %format!("{error:#}"), "{message}");
    }
}

/// Runs `zoxide` with `args` and returns what it prints.
fn run<S: AsRef<OsStr>>(args: impl IntoIterator<Item = S>) -> Result<String> {
    let output = Command::new("zoxide").args(args).output().context("Failed to run zoxide")?;
    ensure!(output.status.success(), "zoxide failed: {}", String::from_utf8_lossy(&output.stderr).trim());
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The directory [`dirs`] lists `dir` as: the root of its git repository, else `dir`.
pub fn listed_as(dir: &Path) -> &Path {
    repo_root(dir).unwrap_or(dir)
}

/// The nearest directory, from `dir` up, that holds a `.git` directory or file.
fn repo_root(dir: &Path) -> Option<&Path> {
    dir.ancestors().find(|dir| dir.join(".git").exists())
}

/// Whether `dir` is in one of `include` when any are set, and in no temporary directory or
/// `exclude`.
fn is_allowed(dir: &Path, include: &[PathBuf], exclude: &[PathBuf]) -> bool {
    let included = include.is_empty() || include.iter().any(|root| dir.starts_with(root));
    let excluded =
        TEMP_DIRS.iter().map(Path::new).chain(exclude.iter().map(PathBuf::as_path)).any(|root| dir.starts_with(root));
    included && !excluded
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::{fake::FakeZoxide, *};

    #[rstest]
    #[case::the_root_itself("repo", Some("repo"))]
    #[case::a_subdirectory("repo/src/bin", Some("repo"))]
    #[case::a_worktree_with_a_git_file("repo/worktree/src", Some("repo/worktree"))]
    #[case::outside_any_repository("plain", None)]
    fn repo_root_is_the_nearest_directory_with_git(#[case] dir: &str, #[case] root: Option<&str>) {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(temp.path().join("repo/.git")).unwrap();
        std::fs::create_dir_all(temp.path().join("repo/src/bin")).unwrap();
        std::fs::create_dir_all(temp.path().join("repo/worktree/src")).unwrap();
        std::fs::write(temp.path().join("repo/worktree/.git"), "gitdir: elsewhere").unwrap();
        std::fs::create_dir_all(temp.path().join("plain")).unwrap();

        let dir = temp.path().join(dir);

        assert_eq!(repo_root(&dir), root.map(|root| temp.path().join(root)).as_deref());
    }

    #[rstest]
    #[case::temporary(&[], "/private/var/folders/kf/abc/C", false)]
    #[case::an_excluded_dir(&[], "/home/me/Library", false)]
    #[case::sharing_a_prefix_with_one(&[], "/home/me/Library2", true)]
    #[case::anywhere_else_without_include(&[], "/home/me/Projects", true)]
    #[case::in_an_included_dir(&["/home/me"], "/home/me/Projects", true)]
    #[case::outside_the_included_dirs(&["/home/me/Projects"], "/home/me/Notes", false)]
    #[case::excluded_inside_an_included_dir(&["/home/me"], "/home/me/Library/Caches", false)]
    fn dirs_are_allowed_when_included_and_not_excluded(
        #[case] include: &[&str],
        #[case] dir: &str,
        #[case] allowed: bool,
    ) {
        let include: Vec<PathBuf> = include.iter().map(PathBuf::from).collect();

        assert_eq!(is_allowed(Path::new(dir), &include, &["/home/me/Library".into()]), allowed);
    }

    #[test]
    fn removing_a_repository_removes_every_ranked_directory_listed_as_it() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (repo, src, other) = (root.join("repo"), root.join("repo/src"), root.join("other"));
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let zoxide = set_client(FakeZoxide::ranking(&[&src, &other, &repo]));

        remove(&repo).unwrap();

        assert_eq!(zoxide.ranked_dirs(), [other]);
    }
}
