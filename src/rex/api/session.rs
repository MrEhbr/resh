//! `session.*` methods.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize, de::IgnoredAny};

use super::{Method, lua_list, terminal::ProgramStatus};
use crate::rex::ids::{BlockId, SessionId, WindowId};

/// The output of `sessions.lua`.
#[derive(Debug, Deserialize)]
pub(crate) struct SessionList {
    #[serde(deserialize_with = "lua_list")]
    pub(crate) sessions: Vec<RexSession>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RexSession {
    pub session_id: SessionId,
    #[serde(default)]
    pub label: String,
    /// The program status records of the session's terminals.
    #[serde(default, deserialize_with = "lua_list")]
    pub records: Vec<ProgramStatus>,
}

#[cfg(test)]
impl RexSession {
    pub(crate) fn new(id: &str, label: &str) -> Self {
        Self { session_id: SessionId::new(id), label: label.into(), records: Vec::new() }
    }

    /// This session with one bare record per state.
    pub(crate) fn with_states(self, states: &[super::terminal::ProgramState]) -> Self {
        Self { records: states.iter().map(|&s| ProgramStatus::new(s)).collect(), ..self }
    }
}

/// What `rex::create` runs for a new session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSession {
    pub name: String,
    pub path: PathBuf,
    pub command: Option<String>,
    pub windows: Vec<NewWindow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewWindow {
    pub label: String,
    pub path: PathBuf,
    pub command: Option<String>,
}

/// The session and every window, each a shell that types its command.
#[derive(Debug, Serialize)]
pub(crate) struct CreateSession<'a> {
    label: &'a str,
    initial_windows: Vec<InitialWindow<'a>>,
}

impl Method for CreateSession<'_> {
    type Output = Created;

    const NAME: &'static str = "session.create";
}

impl<'a> From<&'a NewSession> for CreateSession<'a> {
    fn from(plan: &'a NewSession) -> Self {
        let main = InitialWindow::new(None, &plan.path, plan.command.as_deref());
        let tabs = plan.windows.iter().map(|w| InitialWindow::new(Some(&w.label), &w.path, w.command.as_deref()));
        Self { label: &plan.name, initial_windows: std::iter::once(main).chain(tabs).collect() }
    }
}

/// Block flavor of a terminal running the user's shell.
const SHELL: &str = "com.superlogical.terminal.shell";

#[derive(Debug, Serialize)]
struct InitialWindow<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    window_label: Option<&'a str>,
    layout: Layout<'a>,
}

impl<'a> InitialWindow<'a> {
    fn new(label: Option<&'a str>, cwd: &'a Path, command: Option<&str>) -> Self {
        let options = ShellOptions { cwd, initial_input: command.map(|c| format!("{c}\r")) };
        Self { window_label: label, layout: Layout { block: Block { flavor: SHELL, options } } }
    }
}

#[derive(Debug, Serialize)]
struct Layout<'a> {
    block: Block<'a>,
}

#[derive(Debug, Serialize)]
struct Block<'a> {
    flavor: &'static str,
    options: ShellOptions<'a>,
}

#[derive(Debug, Serialize)]
struct ShellOptions<'a> {
    cwd: &'a Path,
    /// Typed into the shell once it starts; a command followed by Enter.
    #[serde(skip_serializing_if = "Option::is_none")]
    initial_input: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Created {
    pub(crate) session_id: SessionId,
    pub(crate) initial_windows: Vec<CreatedWindow>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CreatedWindow {
    pub(crate) window_id: WindowId,
}

#[derive(Debug, Serialize)]
pub(crate) struct FocusWindow<'a> {
    pub(crate) session_id: &'a SessionId,
    pub(crate) window_id: &'a WindowId,
}

impl Method for FocusWindow<'_> {
    type Output = IgnoredAny;

    const NAME: &'static str = "session.focus_window";
}

#[derive(Debug, Serialize)]
pub(crate) struct DestroySession<'a> {
    pub(crate) session_id: &'a SessionId,
}

impl Method for DestroySession<'_> {
    type Output = IgnoredAny;

    const NAME: &'static str = "session.destroy";
}

#[derive(Debug, Serialize)]
pub(crate) struct ViewSession<'a> {
    pub(crate) session_id: &'a SessionId,
}

impl Method for ViewSession<'_> {
    type Output = SessionView;

    const NAME: &'static str = "session.view";
}

#[derive(Debug, Deserialize)]
pub(crate) struct SessionView {
    active_window_id: Option<WindowId>,
    #[serde(default)]
    windows: Vec<WindowView>,
}

impl SessionView {
    /// The focused block of the active window.
    pub(crate) fn focused_block(&self) -> Option<&BlockId> {
        let active = self.active_window_id.as_ref()?;
        self.windows.iter().find(|w| w.window_id == *active)?.focused_block_id.as_ref()
    }
}

#[derive(Debug, Deserialize)]
struct WindowView {
    window_id: WindowId,
    focused_block_id: Option<BlockId>,
}

#[cfg(test)]
mod tests {
    use rstest::rstest;
    use serde_json::{Value, json};

    use super::*;
    use crate::rex::api::{parse, terminal::ProgramState};

    #[rstest]
    #[case::no_sessions(json!({"sessions": {}}), vec![])]
    #[case::no_records(json!({"sessions": [{"session_id": "s1"}]}), vec![vec![]])]
    #[case::empty_records(json!({"sessions": [{"session_id": "s1", "records": {}}]}), vec![vec![]])]
    #[case::unknown_state_is_idle(
        json!({"sessions": [{"session_id": "s1", "records": [
            {"state": "blocked", "block_id": "b1"},
            {"state": "paused", "block_id": "b1"},
        ]}]}),
        vec![vec![ProgramStatus::new(ProgramState::Blocked), ProgramStatus::new(ProgramState::Idle)]]
    )]
    #[case::every_field(
        json!({"sessions": [{"session_id": "s1", "records": [{
            "state": "blocked", "kind": "permission", "msg": "Approve?", "app": "claude-code", "block_id": "b1",
        }]}]}),
        vec![vec![ProgramStatus {
            kind: Some("permission".into()),
            msg: Some("Approve?".into()),
            app: Some("claude-code".into()),
            ..ProgramStatus::new(ProgramState::Blocked)
        }]]
    )]
    fn session_list_reads_lua_tables(#[case] output: Value, #[case] expected: Vec<Vec<ProgramStatus>>) {
        let list: SessionList = parse(output);

        assert_eq!(list.sessions.into_iter().map(|s| s.records).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_non_empty_table_is_not_a_list() {
        let output = json!({"sessions": {"s1": {"session_id": "s1"}}});

        assert!(serde_json::from_value::<SessionList>(output).is_err());
    }

    #[rstest]
    #[case::no_command(
        NewSession { name: "a".into(), path: "/a".into(), command: None, windows: vec![] },
        json!({"label": "a", "initial_windows": [
            {"layout": {"block": {"flavor": "com.superlogical.terminal.shell", "options": {"cwd": "/a"}}}},
        ]})
    )]
    #[case::command_and_tab(
        NewSession {
            name: "a".into(),
            path: "/a".into(),
            command: Some("nvim".into()),
            windows: vec![NewWindow { label: "git".into(), path: "/a/repo".into(), command: Some("gitui".into()) }],
        },
        json!({"label": "a", "initial_windows": [
            {"layout": {"block": {
                "flavor": "com.superlogical.terminal.shell",
                "options": {"cwd": "/a", "initial_input": "nvim\r"},
            }}},
            {"window_label": "git", "layout": {"block": {
                "flavor": "com.superlogical.terminal.shell",
                "options": {"cwd": "/a/repo", "initial_input": "gitui\r"},
            }}},
        ]})
    )]
    fn create_input_has_the_documented_shape(#[case] plan: NewSession, #[case] expected: Value) {
        assert_eq!(serde_json::to_value(CreateSession::from(&plan)).unwrap(), expected);
    }

    #[rstest]
    #[case::active_window(json!("w2"), Some("b2"))]
    #[case::no_active_window(Value::Null, None)]
    fn focused_block_is_the_active_windows(#[case] active: Value, #[case] expected: Option<&str>) {
        let view: SessionView = parse(json!({
            "active_window_id": active,
            "windows": [{"window_id": "w1", "focused_block_id": "b1"}, {"window_id": "w2", "focused_block_id": "b2"}],
        }));

        assert_eq!(view.focused_block(), expected.map(|id| parse::<BlockId>(json!(id))).as_ref());
    }
}
