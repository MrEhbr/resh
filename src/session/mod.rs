//! Sessions resh can go to: running in Rex, or a spec with a directory to start in.

mod sessions;

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use clap::ValueEnum;
use serde::Serialize;
use strum::{Display, VariantArray};
use tracing::instrument;

pub use self::sessions::Sessions;
use crate::{
    config::{SessionConfig, SessionDefaults, SortSource, Template, WildcardConfig, WindowConfig},
    ext::PathExt,
    preview::Preview,
    rex::{self, Host, NewSession, NewWindow, ProgramState, ProgramStatus, SessionId},
    zoxide,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Session {
    Running(Running),
    Spec(Spec),
}

impl Session {
    pub fn name(&self) -> &str {
        match self {
            Session::Running(r) => &r.name,
            Session::Spec(s) => &s.name,
        }
    }

    /// Its directory on the machine it runs on, written with `~` on a host.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Session::Running(r) => r.dir.as_deref(),
            Session::Spec(s) => Some(&s.dir),
        }
    }

    /// Its directory on this machine; `None` for a session on a host.
    pub fn dir(&self) -> Option<&Path> {
        self.path().filter(|_| self.host().is_none())
    }

    /// The host it runs on; `None` for this machine.
    pub fn host(&self) -> Option<&Host> {
        match self {
            Session::Running(r) => r.id.host(),
            Session::Spec(s) => s.host.as_ref(),
        }
    }

    pub fn source(&self) -> Source {
        match self {
            Session::Running(r) => r.source,
            Session::Spec(s) => s.source,
        }
    }

    pub fn running(&self) -> Option<&Running> {
        match self {
            Session::Running(r) => Some(r),
            Session::Spec(_) => None,
        }
    }

    pub fn is_current(&self) -> bool {
        self.running().is_some_and(|r| r.current)
    }

    pub fn key(&self) -> SessionKey {
        match self {
            Session::Running(r) => SessionKey::Id(r.id.clone()),
            Session::Spec(s) => SessionKey::Name(s.name.clone()),
        }
    }

    /// The screen of a running session, else the preview command, else a directory listing.
    pub fn preview(&self) -> Preview {
        match self {
            Session::Running(r) => Preview::Screen {
                session: r.id.clone(),
                block: r.status.as_ref().filter(|s| s.state.wants_user()).map(|s| s.block_id.clone()),
            },
            Session::Spec(s) => s.preview(),
        }
    }

    /// Kills it when running, forgets it when it is a zoxide directory; `None` for other specs.
    pub fn discard(&self) -> Option<Discard> {
        match self {
            Session::Running(running) => Some(Discard::Kill(running.id.clone())),
            Session::Spec(spec) if spec.source == Source::Zoxide => Some(Discard::Forget(spec.dir.clone())),
            Session::Spec(_) => None,
        }
    }
}

/// What ctrl-d in the picker does to a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Discard {
    /// End the running session in Rex.
    Kill(SessionId),
    /// Remove the directory from zoxide.
    Forget(PathBuf),
}

impl Discard {
    #[instrument(name = "session.discard", skip_all, fields(discard = ?self))]
    pub fn run(&self) -> Result<()> {
        match self {
            Discard::Kill(id) => Ok(rex::kill(id)?),
            Discard::Forget(dir) => zoxide::remove(dir),
        }
    }
}

/// A session live in Rex.
#[derive(Debug, Clone, PartialEq)]
pub struct Running {
    pub id: SessionId,
    /// The Rex label, or the id when unlabelled, as `label@host` on a host.
    pub name: String,
    /// Holds resh's own pane.
    pub current: bool,
    /// From the `[[session]]` or directory matched to it; on a host, else where its focused pane is.
    pub dir: Option<PathBuf>,
    pub source: Source,
    /// The most urgent record its programs reported.
    pub status: Option<ProgramStatus>,
}

impl Running {
    pub fn state(&self) -> Option<ProgramState> {
        self.status.as_ref().map(|s| s.state)
    }
}

/// A session resh starts in `dir`; its templates are its own, else the defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    /// The label, as `label@host` on a host.
    pub name: String,
    /// What Rex labels it and `{name}` renders to.
    label: String,
    /// On `host` when set, else on this machine.
    pub dir: PathBuf,
    pub host: Option<Host>,
    pub source: Source,
    command: Option<Template>,
    preview: Option<Template>,
    windows: Vec<String>,
}

impl Spec {
    /// A session with the templates and windows of the first of `wildcards` that matches `dir`, its
    /// templates falling back to `defaults`.
    pub fn bare(
        name: String,
        dir: PathBuf,
        source: Source,
        defaults: &SessionDefaults,
        wildcards: &[WildcardConfig],
    ) -> Self {
        let wildcard = wildcards.iter().find(|w| w.pattern.matches(&dir));
        Self {
            command: wildcard.and_then(|w| w.command.clone()).or_else(|| defaults.command.clone()),
            preview: wildcard.and_then(|w| w.preview.clone()).or_else(|| defaults.preview.clone()),
            windows: wildcard.map(|w| w.windows.clone()).unwrap_or_default(),
            label: name.clone(),
            name,
            dir,
            host: None,
            source,
        }
    }

    /// A `[[session]]`, its templates falling back to `defaults`.
    pub fn configured(session: &SessionConfig, defaults: &SessionDefaults) -> Self {
        Self {
            name: session.qualified_name(),
            label: session.name.clone(),
            dir: session.path.clone(),
            host: session.host.clone(),
            source: Source::Config,
            command: session.command.clone().or_else(|| defaults.command.clone()),
            preview: session.preview.clone().or_else(|| defaults.preview.clone()),
            windows: session.windows.clone(),
        }
    }

    /// The session, tabs and rendered commands that starting it needs; fails when its name or
    /// directory has a control character, or a window is not in `windows`.
    pub fn new_session(&self, windows: &BTreeMap<String, WindowConfig>) -> Result<NewSession> {
        ensure!(
            !self.name.chars().chain(self.dir.to_string_lossy().chars()).any(char::is_control),
            "`{}` has a control character in its name or directory",
            self.name.escape_debug()
        );
        let windows = self
            .windows
            .iter()
            .map(|label| {
                let window = windows.get(label).with_context(|| format!("No [windows.{label}]"))?;
                let cwd = match &window.path {
                    Some(path) if self.host.is_none() => path.expand_home(),
                    Some(path) => path.clone(),
                    None => self.dir.clone(),
                };
                let command = window.command.as_ref().filter(|t| !t.is_blank()).map(|t| t.render(&cwd, &self.label));
                Ok(NewWindow { label: label.clone(), path: cwd, command })
            })
            .collect::<Result<_>>()?;

        Ok(NewSession {
            host: self.host.clone(),
            command: self.render(self.command.as_ref()),
            name: self.label.clone(),
            path: self.dir.clone(),
            windows,
        })
    }

    fn preview(&self) -> Preview {
        if let Some(host) = &self.host {
            return Preview::Remote { host: host.clone(), dir: self.dir.clone() };
        }
        match self.render(self.preview.as_ref()) {
            Some(command) => Preview::Command { command, cwd: self.dir.clone() },
            None => Preview::Folder(self.dir.clone()),
        }
    }

    fn render(&self, template: Option<&Template>) -> Option<String> {
        template.filter(|t| !t.is_blank()).map(|t| t.render(&self.dir, &self.label))
    }
}

/// Where resh learned of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Display, Serialize)]
#[strum(serialize_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// A `[[session]]`.
    Config,
    Zoxide,
    /// A directory typed by the user.
    Dir,
    /// Known only to Rex.
    Rex,
}

/// Which sources a list shows: the picker's tabs and `--source`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Display, VariantArray, ValueEnum)]
#[strum(serialize_all = "lowercase")]
pub enum Scope {
    #[default]
    All,
    Running,
    Config,
    Zoxide,
}

impl Scope {
    /// The scope `step` places after this one, wrapping around.
    pub fn cycle(self, step: isize) -> Self {
        let position = self as isize;
        Self::VARIANTS[(position + step).rem_euclid(Self::VARIANTS.len() as isize) as usize]
    }

    pub fn accepts(self, session: &Session) -> bool {
        match self {
            Scope::All => true,
            Scope::Running => session.running().is_some(),
            Scope::Config => session.source() == Source::Config,
            Scope::Zoxide => session.source() == Source::Zoxide,
        }
    }
}

impl From<&Session> for SortSource {
    fn from(session: &Session) -> Self {
        match session {
            Session::Running(_) => SortSource::Running,
            Session::Spec(spec) if spec.source == Source::Config => SortSource::Config,
            Session::Spec(_) => SortSource::Zoxide,
        }
    }
}

/// Identifies a session across reloads: by id when running, else by its name, which is unique
/// among specs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SessionKey {
    Id(SessionId),
    Name(String),
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::{config::Pattern, rex::BlockId};

    fn defaults() -> SessionDefaults {
        SessionDefaults { command: Some(Template::new("nvim")), preview: Some(Template::new("ls {path}")) }
    }

    fn windows() -> BTreeMap<String, WindowConfig> {
        BTreeMap::from([
            ("git".into(), WindowConfig { command: Some(Template::new("lazygit {name}")), path: None }),
            ("logs".into(), WindowConfig { command: None, path: Some("/var/log".into()) }),
        ])
    }

    fn configured(command: Option<&str>, preview: Option<&str>, windows: &[&str], defaults: &SessionDefaults) -> Spec {
        let session = SessionConfig {
            name: "app".into(),
            path: "/src/app".into(),
            host: None,
            command: command.map(Template::new),
            preview: preview.map(Template::new),
            windows: windows.iter().map(|w| w.to_string()).collect(),
        };
        Spec::configured(&session, defaults)
    }

    fn running(spec: Spec, current: bool) -> Session {
        Session::Running(Running {
            id: SessionId::new("s1"),
            name: spec.name,
            current,
            dir: Some(spec.dir),
            source: spec.source,
            status: None,
        })
    }

    #[test]
    fn key_is_the_session_when_running_else_the_name() {
        let app = configured(None, None, &[], &defaults());

        assert_eq!(Session::Spec(app.clone()).key(), SessionKey::Name("app".into()));
        assert_eq!(running(app, false).key(), SessionKey::Id(SessionId::new("s1")));
    }

    #[test]
    fn new_session_renders_commands_and_window_directories() {
        let new = configured(Some("nvim {path}"), None, &["git", "logs"], &defaults()).new_session(&windows()).unwrap();

        assert_eq!(
            new,
            NewSession {
                host: None,
                name: "app".into(),
                path: "/src/app".into(),
                command: Some("nvim /src/app".into()),
                windows: vec![
                    NewWindow { label: "git".into(), path: "/src/app".into(), command: Some("lazygit app".into()) },
                    NewWindow { label: "logs".into(), path: "/var/log".into(), command: None },
                ],
            }
        );
    }

    #[test]
    fn new_session_needs_every_window_defined() {
        let error = configured(None, None, &["missing"], &defaults()).new_session(&windows()).unwrap_err();

        assert!(error.to_string().contains("[windows.missing]"), "{error}");
    }

    #[rstest]
    #[case::in_the_name("a\x03b", "/src/app")]
    #[case::in_the_path("app", "/src/a\rb")]
    fn new_session_refuses_control_characters(#[case] name: &str, #[case] dir: &str) {
        let spec = Spec::bare(name.into(), dir.into(), Source::Zoxide, &defaults(), &[]);

        let error = spec.new_session(&windows()).unwrap_err();

        assert!(error.to_string().contains("control character"), "{error}");
    }

    #[rstest]
    #[case::own_wins(Some("htop"), Some("nvim"), Some("htop"))]
    #[case::falls_back_to_default(None, Some("nvim"), Some("nvim"))]
    #[case::blank_disables_default(Some(""), Some("nvim"), None)]
    #[case::nothing_configured(None, None, None)]
    fn own_templates_override_the_defaults(
        #[case] own: Option<&str>,
        #[case] default: Option<&str>,
        #[case] expected: Option<&str>,
    ) {
        let defaults = SessionDefaults { command: default.map(Template::new), preview: default.map(Template::new) };
        let spec = configured(own, own, &[], &defaults);

        let command = spec.new_session(&windows()).unwrap().command;
        let preview = Session::Spec(spec).preview();

        assert_eq!(command.as_deref(), expected);
        let folder = Preview::Folder("/src/app".into());
        let shown = expected.map_or(folder, |c| Preview::Command { command: c.into(), cwd: "/src/app".into() });
        assert_eq!(preview, shown);
    }

    #[rstest]
    #[case::the_first_match("/w/api", "make dev", "ls /w/api", &["git"])]
    #[case::a_later_match("/w/deep/api", "make", "tree", &[])]
    #[case::no_match_takes_the_defaults("/x/api", "nvim", "ls /x/api", &[])]
    fn a_bare_spec_takes_the_first_matching_wildcard_over_the_defaults(
        #[case] dir: &str,
        #[case] command: &str,
        #[case] preview: &str,
        #[case] labels: &[&str],
    ) {
        let wildcard = |pattern: &str, command: &str, preview: Option<&str>, windows: &[&str]| WildcardConfig {
            pattern: Pattern::try_from(pattern.to_owned()).unwrap(),
            command: Some(Template::new(command)),
            preview: preview.map(Template::new),
            windows: windows.iter().map(|w| w.to_string()).collect(),
        };
        let wildcards = [wildcard("/w/*", "make dev", None, &["git"]), wildcard("/w/**", "make", Some("tree"), &[])];

        let spec = Spec::bare("api".into(), dir.into(), Source::Zoxide, &defaults(), &wildcards);

        let new = spec.new_session(&windows()).unwrap();
        assert_eq!(new.command.as_deref(), Some(command));
        assert_eq!(new.windows.iter().map(|w| w.label.as_str()).collect::<Vec<_>>(), labels);
        assert_eq!(spec.preview(), Preview::Command { command: preview.into(), cwd: dir.into() });
    }

    #[test]
    fn a_host_spec_has_no_local_directory_and_previews_where_it_starts() {
        let session = SessionConfig {
            name: "api".into(),
            path: "~/api".into(),
            host: Some(Host::new("box")),
            preview: Some(Template::new("ls")),
            ..SessionConfig::default()
        };
        let session = Session::Spec(Spec::configured(&session, &defaults()));

        assert_eq!((session.name(), session.dir(), session.host()), ("api@box", None, Some(&Host::new("box"))));
        assert_eq!(session.preview(), Preview::Remote { host: Host::new("box"), dir: "~/api".into() });
    }

    #[rstest]
    #[case::here_expands_home(None, std::env::home_dir().unwrap().join("w"))]
    #[case::on_a_host_stays_as_written(Some("box"), "~/w".into())]
    fn a_window_path_under_home_is_the_sessions_machines(#[case] host: Option<&str>, #[case] expected: PathBuf) {
        let session = SessionConfig {
            name: "app".into(),
            path: "/src/app".into(),
            host: host.map(Host::new),
            windows: vec!["w".into()],
            ..SessionConfig::default()
        };
        let windows = BTreeMap::from([("w".into(), WindowConfig { command: None, path: Some("~/w".into()) })]);

        let new = Spec::configured(&session, &defaults()).new_session(&windows).unwrap();

        assert_eq!(new.windows[0].path, expected);
    }

    #[rstest]
    #[case::no_status(None, None)]
    #[case::status_not_waiting(Some(ProgramState::Working), None)]
    #[case::status_waiting_on_the_user(Some(ProgramState::Blocked), Some(BlockId::new("b1")))]
    fn preview_shows_the_waiting_pane_else_the_focused_one(
        #[case] state: Option<ProgramState>,
        #[case] block: Option<BlockId>,
    ) {
        let Session::Running(mut session) = running(configured(None, None, &[], &defaults()), false) else {
            unreachable!()
        };
        session.status = state.map(ProgramStatus::new);

        assert_eq!(Session::Running(session).preview(), Preview::Screen { session: SessionId::new("s1"), block });
    }
}
