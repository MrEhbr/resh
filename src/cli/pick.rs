use anyhow::Result;

use crate::{config::Config, tui};

pub fn run(config: &Config) -> Result<()> {
    tui::run(config)
}
