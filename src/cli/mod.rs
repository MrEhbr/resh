pub mod add;
pub mod connect;
pub mod kill;
pub mod last;
pub mod list;
pub mod pick;
pub mod preview;

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueHint};
use clap_verbosity_flag::{Verbosity, WarnLevel};
use tracing::{error, info};

use crate::{config::Config, logging};

#[derive(Debug, Parser)]
#[command(version, about)]
pub struct Args {
    /// Defaults to opening the picker
    #[command(subcommand)]
    pub command: Option<Command>,

    /// Config file; must exist when given [default: $XDG_CONFIG_HOME/resh/resh.toml]
    #[arg(long, short = 'c', value_name = "FILE", value_hint = ValueHint::FilePath, global = true)]
    pub config: Option<PathBuf>,

    #[command(flatten)]
    pub verbosity: Verbosity<WarnLevel>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Pick a session interactively, with a preview
    Pick(pick::Args),
    /// List running, configured and zoxide sessions
    List(list::Args),
    /// Switch to a session, creating it first if needed
    Connect(connect::Args),
    /// Kill a running session, or remove a zoxide directory from zoxide
    Kill(kill::Args),
    /// Switch back to the session resh last switched away from
    Last,
    /// Print the picker's preview of a session
    Preview(preview::Args),
    /// Add a directory to the config as a `[[session]]`
    Add(add::Args),
    /// Print the config file's JSON schema, for `#:schema` in editors that use taplo
    Schema,
}

/// A session `notes` in `/notes` running `nvim`, with a `git` tab running `lazygit`.
#[cfg(test)]
const NOTES: &str = "[defaults]\ncommand = \"nvim\"\n\n[[session]]\nname = \"notes\"\npath = \"/notes\"\nwindows = \
                     [\"git\"]\n\n[windows.git]\ncommand = \"lazygit\"\n";

/// Runs the command; every command but `last` and `schema` loads the config file first.
pub fn route(args: Args) -> Result<()> {
    let _guard = logging::setup(args.verbosity.tracing_level()).context("Failed to initialize logging")?;
    let path = args.config.clone().unwrap_or_else(Config::default_path);
    let config = || Config::load(&path, args.config.is_some()).context("Failed to load configuration");

    info!(version = env!("CARGO_PKG_VERSION"), command = ?args.command, "resh started");
    let result = match args.command {
        None => pick::run(&config()?, pick::Args::default()),
        Some(Command::Pick(cmd_args)) => pick::run(&config()?, cmd_args),
        Some(Command::List(cmd_args)) => list::run(&config()?, cmd_args),
        Some(Command::Connect(cmd_args)) => connect::run(&config()?, cmd_args),
        Some(Command::Kill(cmd_args)) => kill::run(&config()?, cmd_args),
        Some(Command::Last) => last::run(),
        Some(Command::Preview(cmd_args)) => preview::run(&config()?, cmd_args),
        Some(Command::Add(cmd_args)) => add::run(&config()?, &path, cmd_args),
        Some(Command::Schema) => {
            println!("{}", Config::schema());
            Ok(())
        },
    };
    if let Err(error) = &result {
        error!(error = %format!("{error:#}"), "command failed");
    }
    result
}
