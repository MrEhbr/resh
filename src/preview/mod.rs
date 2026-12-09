//! What a session shows before resh goes to it: a pane's screen, a preview command's output, or a
//! folder with its git repository.

mod command;
mod folder;
mod repo;

use std::{path::PathBuf, process::Command, time::Duration};

use anyhow::{Context, Result};
use strum::IntoStaticStr;

pub use self::{
    folder::Folder,
    repo::{Head, History, LineChanges, MONTH, Repo},
};
use crate::rex::{self, BlockId, Host, SessionId};

const COMMAND_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq, Eq, Hash, IntoStaticStr)]
#[strum(serialize_all = "lowercase")]
pub enum Preview {
    /// A pane of a running session: `block`, else the focused one.
    Screen { session: SessionId, block: Option<BlockId> },
    /// A rendered preview command, run by `sh -c` in `cwd`.
    Command { command: String, cwd: PathBuf },
    /// A directory's entries and git repository.
    Folder(PathBuf),
    /// A session not running on `host`, which starts in `dir` there.
    Remote { host: Host, dir: PathBuf },
}

/// What a [`Preview`] found, for the picker to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// A pane's screen and scrollback as escape sequences; its end is the live part.
    Terminal(String),
    /// A preview command's output, possibly with ANSI escapes; its start matters most.
    Output(String),
    /// A directory's entries and what describes it.
    Folder(Box<Folder>),
}

impl Preview {
    /// Whether this is the screen of a session on another host.
    pub fn on_host(&self) -> bool {
        matches!(self, Preview::Screen { session, .. } if session.host().is_some())
    }

    /// Gathers the content; `width` and `height` size the preview command.
    pub fn run(&self, width: u16, height: u16) -> Result<Content> {
        match self {
            Preview::Screen { session, block } => {
                Ok(Content::Terminal(rex::capture(session, block.as_ref())?.unwrap_or_default()))
            },
            Preview::Command { command, cwd } => {
                let mut sh = Command::new("sh");
                sh.arg("-c")
                    .arg(format!("{{ {command}\n}} 2>&1"))
                    .current_dir(cwd)
                    .env("COLUMNS", width.to_string())
                    .env("LINES", height.to_string());
                let output =
                    command::run(sh, COMMAND_TIMEOUT).with_context(|| format!("Preview `{command}` failed"))?;
                Ok(Content::Output(output))
            },
            Preview::Folder(dir) => Ok(Content::Folder(Box::new(Folder::read(dir)?))),
            Preview::Remote { host, dir } => {
                Ok(Content::Output(format!("Not running on {host}; enter starts it in {}\n", dir.display())))
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_output_includes_stderr_and_sees_the_preview_size() {
        let dir = tempfile::tempdir().unwrap();
        let preview =
            Preview::Command { command: "echo $COLUMNS x $LINES; echo oops >&2".into(), cwd: dir.path().into() };

        let content = preview.run(80, 24).unwrap();

        assert_eq!(content, Content::Output("80 x 24\noops\n".into()));
    }
}
