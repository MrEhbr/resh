use std::{
    collections::{HashMap, HashSet},
    num::NonZeroUsize,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use tracing::{Span, field::Empty, instrument, warn};

use crate::{
    config::{Config, SessionDefaults, WildcardConfig},
    ext::PathExt,
    rex::{self, RexSession, SessionId},
    session::{Running, Session, Source, Spec},
    state::State,
    zoxide,
};

/// Sessions in the groups of `sort_order`, by default running, then configured, then zoxide
/// directories; in each group those waiting on the user first, most urgent first, then, in a group
/// that merges sources, by zoxide rank.
#[derive(Debug, Clone, PartialEq)]
pub struct Sessions {
    entries: Vec<Session>,
    /// Index into `entries` of the first entry with each name.
    names: HashMap<String, usize>,
    /// Trailing path components in the name of a directory's session.
    dir_length: NonZeroUsize,
    /// Templates of the specs made for directories.
    defaults: SessionDefaults,
    /// Templates and windows of the specs made for the directories they match.
    wildcards: Vec<WildcardConfig>,
}

impl Sessions {
    /// Running Rex sessions, here and on every host, merged with the configured sessions and zoxide
    /// directories.
    pub fn gather(config: &Config) -> Result<Self> {
        Self::gather_with(config, rex::remote_sessions().iter().flatten().collect())
    }

    /// [`Sessions::gather`] with `remote` as the sessions running on hosts.
    #[instrument(name = "sessions.gather", skip_all, fields(entries = Empty, running = Empty))]
    pub fn gather_with(config: &Config, remote: Vec<RexSession>) -> Result<Self> {
        let mut running = rex::sessions().context("Failed to list Rex sessions")?;
        running.extend(remote);
        let dirs = zoxide::dirs(&config.include, &config.exclude);
        let sessions = Self::merge(config, running, rex::current_session().as_ref(), dirs);
        let span = Span::current();
        span.record("entries", sessions.entries.len());
        span.record("running", sessions.entries.iter().filter(|e| e.running().is_some()).count());
        Ok(sessions)
    }

    /// One per session: configured sessions join running ones of the same name on the same machine,
    /// and each directory without a session joins a local running session named after it that has no
    /// directory, or becomes a zoxide spec under its shortest free name.
    pub fn merge(config: &Config, running: Vec<RexSession>, current: Option<&SessionId>, dirs: Vec<PathBuf>) -> Self {
        let mut sessions = Self {
            entries: Vec::new(),
            names: HashMap::new(),
            dir_length: config.dir_length,
            defaults: config.defaults.clone(),
            wildcards: config.wildcards.clone(),
        };
        for s in running {
            sessions.push(Session::Running(Running {
                name: s.name(),
                current: current == Some(&s.session_id),
                dir: s.session_id.host().and_then(|_| s.dir()),
                id: s.session_id,
                source: Source::Rex,
                status: s.records.into_iter().min_by_key(|r| r.state),
            }));
        }

        for spec in &config.sessions {
            let name = spec.qualified_name();
            match sessions.names.get(&name).map(|&i| &mut sessions.entries[i]) {
                Some(Session::Running(running)) if running.id.host() == spec.host.as_ref() => {
                    running.dir = Some(spec.path.clone());
                    running.source = Source::Config;
                },
                Some(Session::Spec(_)) => {},
                Some(Session::Running(_)) | None => {
                    sessions.push(Session::Spec(Spec::configured(spec, &config.defaults)))
                },
            }
        }

        let ranks: HashMap<PathBuf, usize> = dirs.iter().enumerate().rev().map(|(i, dir)| (dir.clone(), i)).collect();
        let mut paths: HashSet<PathBuf> =
            sessions.entries.iter().filter_map(|e| e.dir().map(Path::to_path_buf)).collect();
        for dir in dirs {
            if !paths.insert(dir.clone()) {
                continue;
            }
            match sessions.place(&dir) {
                Place::Session(i) => {
                    if let Session::Running(running) = &mut sessions.entries[i] {
                        running.dir = Some(dir);
                    }
                },
                Place::New(name) => sessions.push(Session::Spec(Spec::bare(
                    name,
                    dir,
                    Source::Zoxide,
                    &config.defaults,
                    &config.wildcards,
                ))),
            }
        }

        sessions.entries.sort_by_key(|e| {
            let (group, merged) = config.sort_order.group(e.into());
            let waiting = e.running().and_then(Running::state).filter(|s| s.wants_user());
            let rank = e
                .dir()
                .filter(|_| merged || e.running().is_some())
                .and_then(|dir| ranks.get(dir))
                .copied()
                .unwrap_or(usize::MAX);
            (group, waiting.is_none(), waiting, rank)
        });
        sessions.reindex();
        sessions
    }

    pub fn entries(&self) -> &[Session] {
        &self.entries
    }

    pub fn named(&self, name: &str) -> Option<&Session> {
        self.names.get(name).map(|&i| &self.entries[i])
    }

    /// Switches Rex to `session` as [`Sessions::switch`] does, creating it first when it is a spec not
    /// already running on its host, and records a zoxide visit to its directory.
    #[instrument(name = "session.open", skip_all, fields(session = session.name(), id = Empty))]
    pub fn open(config: &Config, session: &Session) -> Result<()> {
        let id = match session {
            Session::Running(running) => running.id.clone(),
            Session::Spec(spec) => match spec.host.as_ref().map(|host| rex::find(host, &spec.label)).transpose()? {
                Some(Some(id)) => id,
                _ => rex::create(&spec.new_session(&config.windows)?)?,
            },
        };
        Span::current().record("id", tracing::field::display(&id));
        Self::switch(&id)?;
        if let Some(Err(error)) = session.dir().map(zoxide::add) {
            zoxide::report(&error, "zoxide visit not recorded");
        }
        Ok(())
    }

    /// Shows `session` in Rex, keeping the session resh runs in as the previous one when it differs.
    pub fn switch(session: &SessionId) -> Result<()> {
        let current = rex::current_session();
        rex::select(session).context("Failed to switch session")?;
        if let Some(Err(error)) = current
            .filter(|current| current != session)
            .map(|current| State::update(|state| state.previous = Some(current)))
        {
            warn!(error = %format!("{error:#}"), "previous session not kept");
        }
        Ok(())
    }

    /// The session in `dir`, else a local running session named after it that has no directory, else
    /// a new spec under its shortest free name.
    pub fn for_dir(&self, dir: PathBuf) -> Session {
        if let Some(entry) = self.entries.iter().find(|e| e.dir() == Some(&dir)) {
            return entry.clone();
        }
        match self.place(&dir) {
            Place::Session(i) => self.entries[i].clone(),
            Place::New(name) => Session::Spec(Spec::bare(name, dir, Source::Dir, &self.defaults, &self.wildcards)),
        }
    }

    fn push(&mut self, session: Session) {
        self.names.entry(session.name().to_owned()).or_insert(self.entries.len());
        self.entries.push(session);
    }

    fn reindex(&mut self) {
        self.names.clear();
        for (i, entry) in self.entries.iter().enumerate() {
            self.names.entry(entry.name().to_owned()).or_insert(i);
        }
    }

    /// Where a directory without a session goes.
    fn place(&self, dir: &Path) -> Place {
        let dir_length = self.dir_length.get();
        let session = dir
            .short_names(dir_length)
            .iter()
            .filter_map(|name| self.names.get(name).copied())
            .find(|&i| self.entries[i].running().is_some_and(|r| r.dir.is_none() && r.id.host().is_none()));
        match session {
            Some(i) => Place::Session(i),
            None => Place::New(dir.free_name(dir_length, |name| self.names.contains_key(name))),
        }
    }
}

enum Place {
    /// The running session without a directory at this index.
    Session(usize),
    New(String),
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::{
        config::SessionConfig,
        rex::{ProgramState, fake::FakeRex},
        state,
    };

    #[rstest]
    #[case::another_session("b", Some("s1"))]
    #[case::the_session_resh_runs_in("a", None)]
    fn opening_a_session_keeps_the_one_resh_runs_in_as_previous(#[case] name: &str, #[case] kept: Option<&str>) {
        let temp = tempfile::tempdir().unwrap();
        state::set_dir(temp.path().to_path_buf());
        let rex = rex::set_client(FakeRex::running(&["a", "b"]).inside("s1"));
        let sessions = Sessions::gather(&Config::default()).unwrap();

        Sessions::open(&Config::default(), sessions.named(name).unwrap()).unwrap();

        assert_eq!(rex.selected().as_deref(), Some(name));
        assert_eq!(State::load().unwrap().previous, kept.map(SessionId::new));
    }

    fn config(sessions: &[(&str, &str)]) -> Config {
        let sessions = sessions
            .iter()
            .map(|&(name, path)| SessionConfig { name: name.into(), path: path.into(), ..SessionConfig::default() })
            .collect();
        Config { sessions, ..Config::default() }
    }

    fn line(entry: &Session) -> String {
        let id = entry.running().map_or("-".into(), |r| r.id.to_string());
        let dir = entry.dir().map_or("-".into(), |p| p.display().to_string());
        format!("{} {} {id} {dir}", entry.name(), entry.source())
    }

    fn summary(sessions: &Sessions) -> Vec<String> {
        sessions.entries().iter().map(line).collect()
    }

    #[test]
    fn running_config_and_zoxide_merge_into_one_entry_per_session() {
        let running = vec![
            RexSession::new("s1", "base"),
            RexSession::new("s2", "Projects/rag"),
            RexSession::new("s3", "Work/app"),
        ];
        let dirs = ["/p/rag", "/w/Work/app", "/notes", "/x/Projects/new"].map(PathBuf::from).to_vec();

        let sessions = Sessions::merge(
            &config(&[("Projects/rag", "/p/rag"), ("notes", "/notes")]),
            running,
            Some(&SessionId::new("s1")),
            dirs,
        );

        assert_eq!(
            summary(&sessions),
            [
                "Projects/rag config s2 /p/rag",
                "Work/app rex s3 /w/Work/app",
                "base rex s1 -",
                "notes config - /notes",
                "Projects/new zoxide - /x/Projects/new",
            ]
        );
    }

    #[test]
    fn host_sessions_are_named_label_at_host_and_join_their_configured_session() {
        let running = vec![
            RexSession::new("s1", "api"),
            RexSession::new("s2", "api").on("box"),
            RexSession::new("s3", "").on("box"),
        ];
        let config = Config::from_text(
            "[[session]]\nname = \"api\"\npath = \"/api\"\n\n[[session]]\nname = \"api\"\nhost = \"box\"\npath = \
             \"/api\"\n\n[[session]]\nname = \"web\"\nhost = \"box\"\npath = \"/web\"\n",
        )
        .unwrap();

        let sessions = Sessions::merge(&config, running, None, vec!["/web".into()]);

        assert_eq!(
            summary(&sessions),
            ["api config s1 /api", "api@box config s2 -", "s3@box rex s3 -", "web@box config - -", "web zoxide - /web"]
        );
    }

    #[test]
    fn a_local_session_named_like_a_host_session_does_not_join_its_config() {
        let config = Config::from_text("[[session]]\nname = \"api\"\nhost = \"box\"\npath = \"~/api\"\n").unwrap();

        let sessions = Sessions::merge(&config, vec![RexSession::new("s1", "api@box")], None, vec![]);

        assert_eq!(summary(&sessions), ["api@box rex s1 -", "api@box config - -"]);
    }

    #[test]
    fn a_directory_named_like_a_host_session_does_not_join_it() {
        let config = Config { dir_length: NonZeroUsize::MIN, ..config(&[]) };
        let running = vec![RexSession::new("s1", "api").on("box")];

        let sessions = Sessions::merge(&config, running, None, vec!["/x/api@box".into()]);

        assert_eq!(summary(&sessions), ["api@box rex s1 -", "x/api@box zoxide - /x/api@box"]);
    }

    #[test]
    fn gather_lists_the_hosts_and_gather_with_takes_them_as_given() {
        rex::set_client(FakeRex::running(&["base"]).on_host("box", &["api"]));
        let names = |sessions: Sessions| sessions.entries().iter().map(|e| e.name().to_owned()).collect::<Vec<_>>();

        let listed = Sessions::gather(&config(&[])).unwrap();
        let given = Sessions::gather_with(&config(&[]), vec![RexSession::new("s9", "web").on("box")]).unwrap();

        assert_eq!(names(listed), ["base", "api@box"]);
        assert_eq!(names(given), ["base", "web@box"]);
    }

    #[test]
    fn sessions_waiting_on_the_user_come_first_most_urgent_first() {
        use ProgramState::{Blocked, Done, Error, Idle, Working};
        let session = |id: &str, states: &[ProgramState]| RexSession::new(id, id).with_states(states);
        let running = vec![
            session("idle", &[Idle]),
            session("done", &[Idle, Done]),
            session("working", &[Working]),
            session("blocked", &[Working, Blocked, Error]),
            session("error", &[Error]),
            session("quiet", &[]),
        ];

        let sessions = Sessions::merge(&config(&[("notes", "/notes")]), running, None, vec![]);

        let order: Vec<_> =
            sessions.entries().iter().map(|e| (e.name(), e.running().and_then(Running::state))).collect();
        assert_eq!(
            order,
            [
                ("blocked", Some(Blocked)),
                ("error", Some(Error)),
                ("done", Some(Done)),
                ("idle", Some(Idle)),
                ("working", Some(Working)),
                ("quiet", None),
                ("notes", None),
            ]
        );
    }

    #[test]
    fn running_sessions_sort_by_zoxide_rank_unranked_last() {
        let running = vec![
            RexSession::new("s1", "old"),
            RexSession::new("s2", "x/new"),
            RexSession::new("s3", "x/top"),
            RexSession::new("s4", "x/late").with_states(&[ProgramState::Blocked]),
        ];
        let dirs = ["/x/top", "/x/late", "/x/new"].map(PathBuf::from).to_vec();

        let sessions = Sessions::merge(&Config::default(), running, None, dirs);

        assert_eq!(
            sessions.entries().iter().map(Session::name).collect::<Vec<_>>(),
            ["x/late", "x/top", "x/new", "old"]
        );
    }

    #[rstest]
    #[case::default("[]", &["blocked", "me", "idle", "a", "b", "z1", "z2"])]
    #[case::waiting_sessions_follow_their_group(r#"["config", "running"]"#, &[
        "a", "b", "blocked", "me", "idle", "z1", "z2",
    ])]
    #[case::merged_by_zoxide_rank_unranked_last(r#"["running", ["config", "zoxide"]]"#, &[
        "blocked", "me", "idle", "z1", "b", "z2", "a",
    ])]
    fn sessions_sort_in_the_groups_of_sort_order(#[case] sort_order: &str, #[case] names: &[&str]) {
        let running = vec![
            RexSession::new("me", "me"),
            RexSession::new("idle", "idle"),
            RexSession::new("blocked", "blocked").with_states(&[ProgramState::Blocked]),
        ];
        let config =
            Config { sort_order: serde_json::from_str(sort_order).unwrap(), ..config(&[("a", "/a"), ("b", "/b")]) };
        let dirs = ["/z1", "/b", "/z2"].map(PathBuf::from).to_vec();

        let sessions = Sessions::merge(&config, running, Some(&SessionId::new("me")), dirs);

        assert_eq!(sessions.entries().iter().map(Session::name).collect::<Vec<_>>(), names);
    }

    #[test]
    fn zoxide_dirs_sharing_a_short_name_get_longer_names() {
        let dirs = ["/a/x/src/app", "/b/y/src/app"].map(PathBuf::from).to_vec();

        let sessions = Sessions::merge(&config(&[]), vec![], None, dirs);

        assert_eq!(summary(&sessions), ["src/app zoxide - /a/x/src/app", "y/src/app zoxide - /b/y/src/app"]);
    }

    #[test]
    fn a_session_created_under_a_longer_name_finds_its_directory_again() {
        let dirs = ["/a/x/src/app", "/b/y/src/app"].map(PathBuf::from).to_vec();

        let sessions = Sessions::merge(&config(&[]), vec![RexSession::new("s1", "y/src/app")], None, dirs);

        assert_eq!(summary(&sessions), ["y/src/app rex s1 /b/y/src/app", "src/app zoxide - /a/x/src/app"]);
    }

    #[test]
    fn a_directory_whose_short_name_is_configured_gets_a_longer_name() {
        let config = Config { dir_length: NonZeroUsize::MIN, ..config(&[("notes", "/notes")]) };

        let sessions = Sessions::merge(&config, vec![], None, vec!["/x/notes".into()]);

        assert_eq!(summary(&sessions), ["notes config - /notes", "x/notes zoxide - /x/notes"]);
    }

    #[rstest]
    #[case::same_path("/p/rag", 2, "Projects/rag config s3 /p/rag")]
    #[case::running_session_named_after_it("/y/x/new", 2, "x/new rex s1 -")]
    #[case::running_session_under_a_longer_name("/me/work/Projects/rag", 2, "work/Projects/rag rex s2 -")]
    #[case::running_session_with_a_directory_elsewhere(
        "/other/Projects/rag",
        2,
        "other/Projects/rag dir - /other/Projects/rag"
    )]
    #[case::stopped_session_never_borrowed("/x/notes", 1, "x/notes dir - /x/notes")]
    fn for_dir_reuses_a_matching_session_or_names_a_new_one(
        #[case] dir: &str,
        #[case] dir_length: usize,
        #[case] expected: &str,
    ) {
        let running = vec![
            RexSession::new("s1", "x/new"),
            RexSession::new("s2", "work/Projects/rag"),
            RexSession::new("s3", "Projects/rag"),
        ];
        let config = Config {
            dir_length: NonZeroUsize::new(dir_length).unwrap(),
            ..config(&[("Projects/rag", "/p/rag"), ("notes", "/notes")])
        };
        let sessions = Sessions::merge(&config, running, None, vec![]);

        let entry = sessions.for_dir(dir.into());

        assert_eq!(line(&entry), expected);
    }

    #[test]
    fn named_finds_an_entry_by_its_exact_name() {
        let running = vec![RexSession::new("s1", "base"), RexSession::new("s2", "work")];
        let config = config(&[("notes", "/notes"), ("work", "/work")]);

        let sessions = Sessions::merge(&config, running, Some(&SessionId::new("s1")), vec!["/z/app".into()]);

        assert_eq!(sessions.named("base").map(line).as_deref(), Some("base rex s1 -"));
        assert_eq!(sessions.named("work").map(line).as_deref(), Some("work config s2 /work"));
        assert_eq!(sessions.named("notes").map(line).as_deref(), Some("notes config - /notes"));
        assert_eq!(sessions.named("z/app").map(line).as_deref(), Some("z/app zoxide - /z/app"));
        assert_eq!(sessions.named("note"), None);
    }
}
