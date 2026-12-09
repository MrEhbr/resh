//! The config file: configured sessions, their windows and defaults, written as [`Template`]s.

mod pattern;
mod sort_order;
mod template;

use std::{
    collections::{BTreeMap, HashSet},
    io,
    num::NonZeroUsize,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use etcetera::BaseStrategy;
use schemars::JsonSchema;
use serde::Deserialize;
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, value};
use tracing::{Span, field::Empty, instrument};

pub use self::{
    pattern::Pattern,
    sort_order::{SortGroup, SortOrder, SortSource},
    template::Template,
};
use crate::{ext::PathExt, rex::Host};

/// Trailing path components in the name of a directory session, unless configured.
const DEFAULT_DIR_LENGTH: NonZeroUsize = NonZeroUsize::new(2).expect("2 is non-zero");

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Trailing path components joined into the name of a directory session.
    pub dir_length: NonZeroUsize,
    /// Directories whose zoxide subdirectories are listed; all are when empty.
    pub include: Vec<PathBuf>,
    /// Directories whose zoxide subdirectories are not listed.
    pub exclude: Vec<PathBuf>,
    /// The order of the list's groups of sources: `running`, `config` and `zoxide`; an array of
    /// sources merges them into one group, ordered by zoxide rank.
    pub sort_order: SortOrder,
    /// Templates of sessions that set none of their own.
    pub defaults: SessionDefaults,
    /// Configured sessions, `[[session]]` tables.
    #[serde(rename = "session")]
    pub sessions: Vec<SessionConfig>,
    /// Templates and windows of directories without a `[[session]]`, by the first pattern they match.
    #[serde(rename = "wildcard")]
    pub wildcards: Vec<WildcardConfig>,
    /// Extra tabs, by the key sessions list in `windows`.
    pub windows: BTreeMap<String, WindowConfig>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            dir_length: DEFAULT_DIR_LENGTH,
            include: Vec::new(),
            exclude: Vec::new(),
            sort_order: SortOrder::default(),
            defaults: SessionDefaults::default(),
            sessions: Vec::new(),
            wildcards: Vec::new(),
            windows: BTreeMap::new(),
        }
    }
}

impl Config {
    /// `resh/resh.toml` in the XDG config directory, `~/.config` unless `XDG_CONFIG_HOME` is set.
    pub fn default_path() -> PathBuf {
        etcetera::choose_base_strategy().map(|dirs| dirs.config_dir()).unwrap_or_default().join("resh/resh.toml")
    }

    /// The JSON schema of the config file, pretty-printed.
    pub fn schema() -> String {
        serde_json::to_string_pretty(&schemars::schema_for!(Config)).expect("a schema is a JSON value")
    }

    /// `file` over the defaults; a missing `file` is an error only when `required`.
    #[instrument(level = "debug", name = "config.load", skip_all, fields(file = %file.display(), found = Empty))]
    pub fn load(file: &Path, required: bool) -> Result<Self> {
        let text = Self::read(file)?;
        Span::current().record("found", text.is_some());
        let text = match text {
            Some(text) => text,
            None if required => bail!("{} does not exist", file.display()),
            None => String::new(),
        };
        let mut config: Self =
            toml_edit::de::from_str(&text).with_context(|| format!("Failed to parse {}", file.display()))?;

        for session in config.sessions.iter_mut().filter(|s| s.host.is_none()) {
            session.path = session.path.expand_home();
        }
        for dir in config.include.iter_mut().chain(&mut config.exclude) {
            *dir = dir.expand_home();
        }
        config.validate()?;
        Ok(config)
    }

    /// Writes `session` into `file` after its last `[[session]]`, keeping comments and layout;
    /// fails when its name or directory is configured or one of its windows is undefined.
    pub fn add_session(&self, file: &Path, session: &SessionConfig) -> Result<()> {
        ensure!(!session.name.trim().is_empty(), "the session name is empty");
        if let Some(existing) =
            self.sessions.iter().find(|s| s.host == session.host && (s.name == session.name || s.path == session.path))
        {
            bail!("`{}` is already configured for {}", existing.name, existing.path.contract_home());
        }
        if let Some(window) = session.windows.iter().find(|w| !self.windows.contains_key(*w)) {
            bail!("no [windows.{window}] is defined");
        }

        let text = Self::read(file)?.unwrap_or_default();
        let mut doc: DocumentMut = text.parse().with_context(|| format!("Failed to parse {}", file.display()))?;
        doc.entry("session")
            .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
            .as_array_of_tables_mut()
            .with_context(|| format!("`session` in {} is not a list of [[session]] tables", file.display()))?
            .push(session.into());

        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("Failed to create {}", dir.display()))?;
        }
        std::fs::write(file, doc.to_string()).with_context(|| format!("Failed to write {}", file.display()))
    }

    fn validate(&self) -> Result<()> {
        self.sort_order.validate()?;
        let mut names = HashSet::new();
        for session in &self.sessions {
            ensure!(!session.name.trim().is_empty(), "a session has an empty name");
            ensure!(
                session.host.as_ref().is_none_or(|host| !host.as_str().trim().is_empty()),
                "session `{}` has an empty host",
                session.name
            );
            ensure!(names.insert(session.qualified_name()), "two sessions are named `{}`", session.qualified_name());
            ensure!(
                session.path.expand_home().is_absolute(),
                "`{}` is not absolute; start it with `/` or `~`",
                session.path.display()
            );
        }
        for wildcard in &self.wildcards {
            ensure!(wildcard.pattern.is_absolute(), "`{}` is not absolute; start it with `/` or `~`", wildcard.pattern);
        }
        let sessions = self.sessions.iter().map(|s| (format!("session `{}`", s.name), &s.windows));
        let wildcards = self.wildcards.iter().map(|w| (format!("wildcard `{}`", w.pattern), &w.windows));
        for (user, windows) in sessions.chain(wildcards) {
            if let Some(window) = windows.iter().find(|w| !self.windows.contains_key(*w)) {
                bail!("{user} uses window `{window}`, which no [windows.{window}] defines");
            }
        }
        let windows = self.windows.values().filter_map(|w| w.path.as_deref());
        for path in windows.chain(self.include.iter().chain(&self.exclude).map(PathBuf::as_path)) {
            ensure!(path.expand_home().is_absolute(), "`{}` is not absolute; start it with `/` or `~`", path.display());
        }
        Ok(())
    }

    /// The text of `file`; `None` when it does not exist.
    fn read(file: &Path) -> Result<Option<String>> {
        match std::fs::read_to_string(file) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).with_context(|| format!("Failed to read {}", file.display())),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SessionDefaults {
    /// Typed into the first tab of a new session.
    pub command: Option<Template>,
    /// Run to preview a session that isn't running.
    pub preview: Option<Template>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema, PartialEq)]
#[cfg_attr(test, derive(Default))]
#[serde(deny_unknown_fields)]
pub struct SessionConfig {
    /// Shown in the picker and given to the Rex session.
    pub name: String,
    /// The session's directory; `~` is the home directory, on `host` when set.
    pub path: PathBuf,
    /// A label from `rex hosts` to run the session on; this machine when unset.
    #[schemars(with = "Option<String>")]
    pub host: Option<Host>,
    /// Overrides `defaults.command`; blank runs nothing.
    pub command: Option<Template>,
    /// Overrides `defaults.preview`; blank shows a directory listing.
    pub preview: Option<Template>,
    /// Keys of `[windows.*]` opened as extra tabs.
    #[serde(default)]
    pub windows: Vec<String>,
}

impl SessionConfig {
    /// The name, as `name@host` on a host.
    pub fn qualified_name(&self) -> String {
        match &self.host {
            Some(host) => host.qualify(&self.name),
            None => self.name.clone(),
        }
    }
}

/// A `[[session]]` table; the path starts with `~` when under the home directory.
impl From<&SessionConfig> for Table {
    fn from(session: &SessionConfig) -> Self {
        let mut table = Table::new();
        table["name"] = value(session.name.as_str());
        table["path"] = value(session.path.contract_home());
        if let Some(host) = &session.host {
            table["host"] = value(host.as_str());
        }
        for (key, template) in [("command", &session.command), ("preview", &session.preview)] {
            if let Some(template) = template {
                table[key] = value(template.to_string());
            }
        }
        if !session.windows.is_empty() {
            table["windows"] = value(session.windows.iter().map(String::as_str).collect::<Array>());
        }
        table
    }
}

/// A `[[wildcard]]`: the templates and windows of the directories matching `pattern`.
#[derive(Debug, Clone, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WildcardConfig {
    /// A glob over directories: `*` matches within one path component and `**` across any number;
    /// a leading `~` is the home directory.
    #[schemars(with = "String")]
    pub pattern: Pattern,
    /// Overrides `defaults.command`; blank runs nothing.
    pub command: Option<Template>,
    /// Overrides `defaults.preview`; blank shows a directory listing.
    pub preview: Option<Template>,
    /// Keys of `[windows.*]` opened as extra tabs.
    #[serde(default)]
    pub windows: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WindowConfig {
    /// Typed into the tab.
    pub command: Option<Template>,
    /// Defaults to the session's path; `~` is the home directory of the session's machine.
    pub path: Option<PathBuf>,
}

#[cfg(test)]
impl Config {
    pub(crate) fn from_text(body: &str) -> Result<Self> {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let file = dir.path().join("resh.toml");
        std::fs::write(&file, body).expect("a writable temporary directory");
        Self::load(&file, true)
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[test]
    fn example_config_loads() {
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("config/resh.toml");

        let config = Config::load(&example, true).unwrap();

        assert!(!config.sessions.is_empty());
    }

    #[test]
    fn window_keys_keep_their_case() {
        let config = Config::from_text(
            "[[session]]\nname = \"a\"\npath = \"/a\"\nwindows = [\"GitUI\"]\n\n[windows.GitUI]\ncommand = \"gitui\"\n",
        )
        .unwrap();

        assert!(config.windows.contains_key("GitUI"));
    }

    #[test]
    fn the_committed_schema_matches_the_config_types() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("config/resh.schema.json");

        assert_eq!(std::fs::read_to_string(file).unwrap_or_default(), Config::schema() + "\n", "run `just schema`");
    }

    #[test]
    fn paths_expand_home() {
        let config = Config::from_text(
            "include = [\"~\"]\nexclude = [\"~/Library\"]\n\n[[session]]\nname = \"a\"\npath = \"~/src\"\n",
        )
        .unwrap();

        let home = std::env::home_dir().unwrap();
        assert_eq!(config.sessions[0].path, home.join("src"));
        assert_eq!(config.include, std::slice::from_ref(&home));
        assert_eq!(config.exclude, [home.join("Library")]);
    }

    #[test]
    fn host_session_and_window_paths_stay_as_written() {
        let config = Config::from_text(
            "[[session]]\nname = \"a\"\npath = \"~/a\"\n\n[[session]]\nname = \"a\"\nhost = \"box\"\npath = \
             \"~/a\"\n\n[windows.git]\npath = \"~\"\n",
        )
        .unwrap();

        let home = std::env::home_dir().unwrap();
        let paths: Vec<_> = config.sessions.iter().map(|s| s.path.clone()).collect();
        assert_eq!(paths, [home.join("a"), "~/a".into()]);
        assert_eq!(config.windows["git"].path, Some("~".into()));
    }

    #[rstest]
    #[case::undefined_window(
        "[[session]]\nname = \"a\"\npath = \"/a\"\nwindows = [\"git\"]\n",
        "which no [windows.git] defines"
    )]
    #[case::empty_name("[[session]]\nname = \" \"\npath = \"/a\"\n", "empty name")]
    #[case::zero_dir_length("dir_length = 0\n", "dir_length")]
    #[case::duplicate_name(
        "[[session]]\nname = \"a\"\npath = \"/a\"\n\n[[session]]\nname = \"a\"\npath = \"/b\"\n",
        "two sessions are named `a`"
    )]
    #[case::duplicate_name_on_a_host(
        "[[session]]\nname = \"a\"\nhost = \"box\"\npath = \"/a\"\n\n[[session]]\nname = \"a\"\nhost = \"box\"\npath = \"/b\"\n",
        "two sessions are named `a@box`"
    )]
    #[case::local_name_taken_by_a_host_session(
        "[[session]]\nname = \"a@box\"\npath = \"/a\"\n\n[[session]]\nname = \"a\"\nhost = \"box\"\npath = \"/b\"\n",
        "two sessions are named `a@box`"
    )]
    #[case::empty_host("[[session]]\nname = \"a\"\nhost = \" \"\npath = \"/a\"\n", "session `a` has an empty host")]
    #[case::relative_session_path("[[session]]\nname = \"a\"\npath = \"src/a\"\n", "`src/a` is not absolute")]
    #[case::relative_window_path("[windows.git]\npath = \"repo\"\n", "`repo` is not absolute")]
    #[case::relative_include("include = [\"Projects\"]\n", "`Projects` is not absolute")]
    #[case::relative_exclude("exclude = [\"Library\"]\n", "`Library` is not absolute")]
    #[case::sort_order_listing_a_source_twice(
        "sort_order = [\"config\", [\"config\"]]\n",
        "sort_order lists `config` more than once"
    )]
    #[case::sort_order_with_an_unknown_source(
        "sort_order = [[\"running\", \"tmux\"]]\n",
        "unknown variant `tmux`, expected one of `running`, `config`, `zoxide`"
    )]
    #[case::relative_wildcard("[[wildcard]]\npattern = \"Work/*\"\n", "`Work/*` is not absolute")]
    #[case::malformed_wildcard("[[wildcard]]\npattern = \"/w/[\"\n", "unclosed character class")]
    #[case::wildcard_with_an_undefined_window(
        "[[wildcard]]\npattern = \"/w/*\"\nwindows = [\"git\"]\n",
        "wildcard `/w/*` uses window `git`, which no [windows.git] defines"
    )]
    fn invalid_config_is_rejected(#[case] body: &str, #[case] message: &str) {
        let error = format!("{:#}", Config::from_text(body).unwrap_err());

        assert!(error.contains(message), "{error}");
    }
}
