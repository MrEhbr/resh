//! Logs to `$XDG_STATE_HOME/resh/resh.log`, by default `~/.local/state/resh/resh.log`.

use std::fs::OpenOptions;

use anyhow::{Context, Result};
use etcetera::BaseStrategy;
use tracing::{Level, level_filters::LevelFilter};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::{EnvFilter, Layer, fmt::format::FmtSpan, layer::SubscriberExt, util::SubscriberInitExt};

/// Starts logging at `level` unless `RUST_LOG` is set, with each span's time logged when it closes;
/// hold the guard until exit to flush the log.
pub fn setup(level: Option<Level>) -> Result<WorkerGuard> {
    let state = etcetera::choose_base_strategy()?.state_dir().context("no state directory for the log")?;
    let path = state.join("resh/resh.log");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("Failed to create {}", dir.display()))?;
    }
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("Failed to open log file: {}", path.display()))?;
    let (writer, guard) = tracing_appender::non_blocking(file);

    let filter = EnvFilter::builder().with_default_directive(LevelFilter::from(level).into()).from_env_lossy();
    let layer = tracing_subscriber::fmt::layer()
        .compact()
        .with_line_number(true)
        .with_span_events(FmtSpan::CLOSE)
        .with_writer(writer)
        .with_ansi(false);
    tracing_subscriber::registry()
        .with(layer.with_filter(filter))
        .try_init()
        .context("Failed to initialize logging")?;

    Ok(guard)
}
