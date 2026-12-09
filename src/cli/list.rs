use std::{
    fmt,
    io::{self, Write},
    path::Path,
};

use anyhow::Result;
use clap::{Parser, ValueEnum};
use serde::Serialize;
use tracing::instrument;

use crate::{
    config::Config,
    rex::{Host, ProgramState, SessionId},
    session::{Running, Scope, Session, Sessions, Source},
};

#[derive(Debug, Parser)]
pub struct Args {
    /// How entries are printed
    #[arg(long, value_enum, default_value_t)]
    pub format: Format,
    /// Only the sessions from this source
    #[arg(long, value_enum, default_value_t)]
    pub source: Scope,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum Format {
    #[default]
    Text,
    Json,
}

#[instrument(name = "cmd.list", skip_all)]
pub fn run(config: &Config, args: Args) -> Result<()> {
    let sessions = Sessions::gather(config)?;
    match write(&sessions, args.source, args.format, io::stdout().lock()) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => Ok(result?),
    }
}

/// Writes the sessions `scope` accepts to `out` as `format`: a line each, or one JSON array.
fn write(sessions: &Sessions, scope: Scope, format: Format, mut out: impl Write) -> io::Result<()> {
    let listed: Vec<Listed> =
        sessions.entries().iter().filter(|session| scope.accepts(session)).map(Listed::from).collect();
    match format {
        Format::Text => listed.iter().try_for_each(|entry| writeln!(out, "{entry}")),
        Format::Json => {
            serde_json::to_writer_pretty(&mut out, &listed).map_err(io::Error::from).and_then(|()| writeln!(out))
        },
    }
}

/// A session as `resh list` prints it.
#[derive(Debug, Serialize)]
struct Listed<'a> {
    name: &'a str,
    source: Source,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_id: Option<&'a SessionId>,
    path: Option<&'a Path>,
    #[serde(skip_serializing_if = "Option::is_none")]
    host: Option<&'a Host>,
    #[serde(skip_serializing_if = "Option::is_none")]
    program_state: Option<ProgramState>,
}

impl<'a> From<&'a Session> for Listed<'a> {
    fn from(session: &'a Session) -> Self {
        let status = match session {
            Session::Running(r) if r.current => "current",
            Session::Running(_) => "running",
            Session::Spec(_) => "stopped",
        };
        Self {
            name: session.name(),
            source: session.source(),
            status,
            session_id: session.running().map(|r| &r.id),
            path: session.path(),
            host: session.host(),
            program_state: session.running().and_then(Running::state),
        }
    }
}

/// Name, source and `running` when it runs, tab-separated.
impl fmt::Display for Listed<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = if self.session_id.is_some() { "running" } else { "" };
        write!(f, "{}\t{}\t{state}", self.name, self.source)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::{
        cli::NOTES,
        rex::{ProgramState, RexSession},
    };

    /// What `write` prints of `scope` for the sessions `config_body` configures, `running`, and `s1`
    /// current.
    fn written(config_body: &str, running: Vec<RexSession>, scope: Scope, format: Format) -> String {
        let sessions =
            Sessions::merge(&Config::from_text(config_body).unwrap(), running, Some(&SessionId::new("s1")), vec![]);
        let mut out = Vec::new();
        write(&sessions, scope, format, &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn text_has_a_line_per_session_with_its_source_and_status() {
        let text = written(NOTES, vec![RexSession::new("s2", "base")], Scope::All, Format::Text);

        assert_eq!(text, "base\trex\trunning\nnotes\tconfig\t\n");
    }

    #[rstest::rstest]
    #[case::running(Scope::Running, "base\trex\trunning\n")]
    #[case::config(Scope::Config, "notes\tconfig\t\n")]
    #[case::zoxide_without_directories(Scope::Zoxide, "")]
    fn source_lists_only_its_sessions(#[case] scope: Scope, #[case] expected: &str) {
        let text = written(NOTES, vec![RexSession::new("s2", "base")], scope, Format::Text);

        assert_eq!(text, expected);
    }

    #[test]
    fn json_lists_each_session_with_its_status_in_order() {
        let running = vec![
            RexSession::new("s1", "base"),
            RexSession::new("s2", "work").with_states(&[ProgramState::Idle, ProgramState::Blocked]),
            RexSession::new("s3", "api").on("box"),
        ];

        let json = written(
            "[[session]]\nname = \"notes\"\npath = \"/notes\"\n\n[[session]]\nname = \"work\"\npath = \"/work\"\n",
            running,
            Scope::All,
            Format::Json,
        );

        assert_eq!(
            serde_json::from_str::<Value>(&json).unwrap(),
            json!([
                {
                    "name": "work",
                    "source": "config",
                    "status": "running",
                    "session_id": "s2",
                    "path": "/work",
                    "program_state": "blocked"
                },
                {"name": "api@box", "source": "rex", "status": "running", "session_id": "s3", "path": null, "host": "box"},
                {"name": "notes", "source": "config", "status": "stopped", "path": "/notes"},
                {"name": "base", "source": "rex", "status": "current", "session_id": "s1", "path": null}
            ])
        );
    }
}
