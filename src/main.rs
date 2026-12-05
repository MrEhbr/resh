use anyhow::Result;
use clap::{CommandFactory, Parser};
use clap_complete::CompleteEnv;

fn run() -> Result<()> {
    resh::cli::route(resh::cli::Args::parse())
}

fn main() {
    CompleteEnv::with_factory(resh::cli::Args::command).complete();
    if let Err(error) = run() {
        eprintln!("Error: {:?}", error);
        std::process::exit(1);
    }
}
