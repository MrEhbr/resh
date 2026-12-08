use anyhow::Result;
use clap::Parser;

use crate::{config::Config, session::Scope, tui};

#[derive(Debug, Default, Parser)]
pub struct Args {
    /// The tab the picker opens on
    #[arg(long, value_enum, default_value_t)]
    pub source: Scope,
}

pub fn run(config: &Config, args: Args) -> Result<()> {
    tui::run(config, args.source)
}
