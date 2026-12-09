use anyhow::{Context, Result};
use clap::Parser;
use clap_complete::engine::ArgValueCompleter;
use tracing::instrument;

use super::connect::complete_name;
use crate::{config::Config, session::Sessions};

#[derive(Debug, Parser)]
pub struct Args {
    /// Session name, as `resh list` prints it
    #[arg(add = ArgValueCompleter::new(complete_name))]
    pub name: String,
}

/// Kills the running session `name`, or removes the zoxide directory `name` from zoxide, as ctrl-d
/// does in the picker.
#[instrument(name = "cmd.kill", skip_all)]
pub fn run(config: &Config, args: Args) -> Result<()> {
    let sessions = Sessions::gather(config)?;
    let session = sessions.named(&args.name).with_context(|| format!("No session named `{}`", args.name))?;
    session.discard().with_context(|| format!("`{}` isn't running", args.name))?.run()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::{
        cli::NOTES,
        rex::{self, fake::FakeRex},
        zoxide::{self, fake::FakeZoxide},
    };

    fn kill(name: &str) -> Result<()> {
        run(&Config::from_text(NOTES).unwrap(), Args { name: name.into() })
    }

    #[test]
    fn kill_ends_a_running_session() {
        let rex = rex::set_client(FakeRex::running(&["base", "other"]));

        kill("base").unwrap();

        assert_eq!(rex.labels(), ["other"]);
    }

    #[test]
    fn kill_removes_a_zoxide_directory_from_zoxide() {
        let zoxide = zoxide::set_client(FakeZoxide::ranking(&[Path::new("/x/rag"), Path::new("/x/other")]));

        kill("x/rag").unwrap();

        assert_eq!(zoxide.ranked_dirs(), [Path::new("/x/other")]);
    }

    #[test]
    fn kill_ends_only_the_session_on_the_named_host() {
        let rex = rex::set_client(FakeRex::running(&["api"]).on_host("box", &["api"]));

        kill("api@box").unwrap();

        assert_eq!(rex.labels(), ["api"]);
    }

    #[rstest::rstest]
    #[case::a_configured_session_not_running("notes", "`notes` isn't running")]
    #[case::an_unknown_name("nope", "No session named `nope`")]
    fn kill_fails_without_a_session_to_remove(#[case] name: &str, #[case] message: &str) {
        let rex = rex::set_client(FakeRex::running(&["base"]));

        assert_eq!(kill(name).unwrap_err().to_string(), message);
        assert_eq!(rex.labels(), ["base"]);
    }
}
