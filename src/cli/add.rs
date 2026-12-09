use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Parser, ValueHint};
use tracing::{info, instrument};

use super::connect;
use crate::{
    config::{Config, SessionConfig, Template},
    ext::PathExt,
};

#[derive(Debug, Parser)]
pub struct Args {
    /// Directory of the session [default: the current directory]
    #[arg(value_hint = ValueHint::DirPath)]
    pub dir: Option<PathBuf>,

    /// Session name [default: the directory's shortest free name]
    #[arg(long)]
    pub name: Option<String>,

    /// Typed into the first tab; {path} and {name} are replaced
    #[arg(long)]
    pub command: Option<String>,

    /// Output shown in the picker while the session isn't running
    #[arg(long)]
    pub preview: Option<String>,

    /// A [windows.*] key opened as an extra tab; repeatable
    #[arg(long = "window", value_name = "LABEL")]
    pub windows: Vec<String>,

    /// Create the directory, with its parents, when it doesn't exist
    #[arg(long)]
    pub create: bool,

    /// Switch to the session once it is added
    #[arg(long)]
    pub connect: bool,
}

#[instrument(name = "cmd.add", skip_all)]
pub fn run(config: &Config, file: &Path, args: Args) -> Result<()> {
    let dir = args.dir.as_deref().unwrap_or(Path::new("."));
    if args.create {
        std::fs::create_dir_all(dir.expand_home()).with_context(|| format!("Failed to create {}", dir.display()))?;
    }
    let dir = dir.resolve_dir()?;
    let session = SessionConfig {
        name: args.name.unwrap_or_else(|| {
            dir.free_name(config.dir_length.get(), |name| {
                config.sessions.iter().any(|s| s.host.is_none() && s.name == name)
            })
        }),
        path: dir,
        host: None,
        command: args.command.map(Template::new),
        preview: args.preview.map(Template::new),
        windows: args.windows,
    };

    config.add_session(file, &session)?;
    info!(name = %session.name, path = %session.path.display(), file = %file.display(), "session added to config");
    println!("Added {} ({}) to {}", session.name, session.path.contract_home(), file.display());
    if args.connect {
        let config = Config::load(file, true).context("Failed to reload the configuration")?;
        connect::run(&config, connect::Args { target: session.name })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rex::{self, fake::FakeRex};

    #[test]
    fn add_with_connect_switches_to_the_added_session() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().canonicalize().unwrap().join("code/app");
        std::fs::create_dir_all(&dir).unwrap();
        let file = home.path().join("resh.toml");
        let rex = rex::set_client(FakeRex::default());
        let args = Args::try_parse_from(["add", "--connect", dir.to_str().unwrap()]).unwrap();

        run(&Config::default(), &file, args).unwrap();

        assert_eq!(rex.selected().as_deref(), Some("code/app"));
        assert_eq!(rex.created("code/app").unwrap().path, dir);
    }
}
