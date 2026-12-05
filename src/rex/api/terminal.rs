//! `com.superlogical.terminal.*` block methods.

use serde::{Deserialize, Serialize};
use strum::Display;

use super::Method;
use crate::rex::ids::{BlockId, SessionId};

/// Most bytes of terminal output read in one reply; the server's limit.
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

/// A block method's input: the block and the method's own arguments.
#[derive(Debug, Serialize)]
pub(crate) struct InBlock<'a, A> {
    pub(crate) session_id: &'a SessionId,
    pub(crate) block_id: &'a BlockId,
    pub(crate) args: A,
}

/// Escape sequences without trailing spaces.
#[derive(Debug, Serialize)]
pub(crate) struct FormatVt {
    format: &'static str,
    trim: bool,
    max_bytes: u64,
}

impl FormatVt {
    pub(crate) const PART: Self = Self { format: "vt", trim: true, max_bytes: MAX_PART };
}

impl Method for InBlock<'_, FormatVt> {
    type Output = Formatted;

    const NAME: &'static str = "com.superlogical.terminal.format";
}

#[derive(Debug, Deserialize)]
pub(crate) struct Formatted {
    pub(crate) content: String,
    id: Option<u64>,
    total: Option<u64>,
}

impl Formatted {
    /// The read of the rest of the output, at most its last [`MAX_PART`] bytes, when `content` holds
    /// only its start.
    pub(crate) fn tail(&self) -> Option<BlobRead> {
        let id = self.id?;
        let offset = self.total?.saturating_sub(MAX_PART).max(self.content.len() as u64);
        Some(BlobRead { id, offset, max_bytes: MAX_PART })
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(crate) struct BlobRead {
    id: u64,
    pub(crate) offset: u64,
    max_bytes: u64,
}

impl Method for InBlock<'_, &BlobRead> {
    type Output = Blob;

    const NAME: &'static str = "com.superlogical.terminal.blob_read";
}

#[derive(Debug, Deserialize)]
pub(crate) struct Blob {
    pub(crate) data: String,
    /// Whether `data` reaches the end of the result.
    #[serde(default)]
    pub(crate) eof: bool,
}

#[cfg(test)]
mod tests {
    use rstest::rstest;
    use serde_json::{Value, json};

    use super::*;
    use crate::rex::api::parse;

    #[rstest]
    #[case::whole_output(json!({"content": "abc"}), None)]
    #[case::rest_after_the_content(
        json!({"content": "abc", "id": 7, "total": 100}),
        Some(BlobRead { id: 7, offset: 3, max_bytes: 983_040 })
    )]
    #[case::last_part_of_long_output(
        json!({"content": "abc", "id": 7, "total": 983_050}),
        Some(BlobRead { id: 7, offset: 10, max_bytes: 983_040 })
    )]
    fn only_partial_output_reads_its_tail(#[case] reply: Value, #[case] expected: Option<BlobRead>) {
        assert_eq!(parse::<Formatted>(reply).tail(), expected);
    }

    #[test]
    fn format_input_has_the_documented_shape() {
        let input = InBlock { session_id: &parse(json!("s1")), block_id: &parse(json!("b1")), args: FormatVt::PART };

        assert_eq!(
            serde_json::to_value(input).unwrap(),
            json!({"session_id": "s1", "block_id": "b1", "args": {"format": "vt", "trim": true, "max_bytes": 983_040}})
        );
    }
}
