//! `com.superlogical.terminal.*` block methods.

use serde::{Deserialize, Serialize};
use strum::Display;

use crate::rex::ids::{BlockId, SessionId};

/// Most bytes of terminal output read in one call; the server's limit.
const MAX_PART: u64 = 960 * 1024;

/// A program status record: what a program in one terminal reported with OSC 7501.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProgramStatus {
    pub state: ProgramState,
    /// What a blocked program waits for: `permission`, `question` or `auth`.
    #[serde(default)]
    pub kind: Option<String>,
    /// One line from the program, which may hold control characters.
    #[serde(default)]
    pub msg: Option<String>,
    /// The program's name, such as `claude-code`.
    #[serde(default)]
    pub app: Option<String>,
    /// The terminal it came from.
    pub block_id: BlockId,
}

#[cfg(test)]
impl ProgramStatus {
    /// A bare record in block `b1`.
    pub(crate) fn new(state: ProgramState) -> Self {
        Self { state, kind: None, msg: None, app: None, block_id: BlockId::new("b1") }
    }
}

/// What a program in a terminal reported with OSC 7501, most urgent first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize, Display)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub enum ProgramState {
    /// Waiting for the user.
    Blocked,
    Error,
    /// Finished, with a result the user hasn't seen.
    Done,
    Working,
    /// Also any state this version of resh doesn't know.
    #[serde(other)]
    Idle,
}

impl ProgramState {
    /// Whether the program waits on the user: blocked, failed, or done.
    ///
    /// ```
    /// # use resh::rex::ProgramState;
    /// assert!(ProgramState::Blocked.wants_user());
    /// assert!(!ProgramState::Working.wants_user());
    /// ```
    pub fn wants_user(self) -> bool {
        self <= Self::Done
    }
}

/// The input of `capture.lua`.
#[derive(Debug, Serialize)]
pub(crate) struct Capture<'a> {
    session_id: &'a SessionId,
    #[serde(skip_serializing_if = "Option::is_none")]
    block_id: Option<&'a BlockId>,
    max_bytes: u64,
}

impl<'a> Capture<'a> {
    /// Pane `block_id` of the session, else its focused pane.
    pub(crate) fn new(session_id: &'a SessionId, block_id: Option<&'a BlockId>) -> Self {
        Self { session_id, block_id, max_bytes: MAX_PART }
    }
}

/// The output of `capture.lua`.
#[derive(Debug, Deserialize)]
pub(crate) struct Captured {
    /// `None` when the session has no focused pane.
    #[serde(default)]
    pub(crate) content: Option<String>,
}

#[cfg(test)]
mod tests {
    use rstest::rstest;
    use serde_json::{Value, json};

    use super::*;
    use crate::rex::api::parse;

    #[rstest]
    #[case::a_pane(Some("b1"), json!({"session_id": "s1", "block_id": "b1", "max_bytes": 983_040}))]
    #[case::the_focused_pane(None, json!({"session_id": "s1", "max_bytes": 983_040}))]
    fn capture_input_has_the_shape_capture_lua_reads(#[case] block: Option<&str>, #[case] expected: Value) {
        let (session, block) = (parse(json!("s1")), block.map(|b| parse(json!(b))));

        assert_eq!(serde_json::to_value(Capture::new(&session, block.as_ref())).unwrap(), expected);
    }
}
