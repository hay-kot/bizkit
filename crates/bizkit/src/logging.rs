//! Tracing setup. Logs go to stderr so stdout stays free for command output.

use anyhow::Context as _;
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt;
use tracing_subscriber::prelude::*;

use crate::cli::LogLevel;

/// Installs the global subscriber, logging to stderr.
pub(crate) fn init(level: LogLevel, color: bool) -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(filter(level))
        .with(fmt::layer().with_writer(std::io::stderr).with_ansi(color))
        .try_init()
        .context("installing the tracing subscriber")
}

/// `level` for everything, except that sqlx logs each statement at debug,
/// which at debug level buries the app's own lines. sqlx stays at warn, which
/// keeps its slow-statement warnings.
fn filter(level: LogLevel) -> Targets {
    let level = LevelFilter::from(level);
    Targets::new().with_default(level).with_target("sqlx", level.min(LevelFilter::WARN))
}

#[cfg(test)]
mod tests {
    use tracing::Level;

    use super::*;

    #[test]
    fn sql_statements_stay_out_of_debug_logs() {
        let debug = filter(LogLevel::Debug);
        assert!(debug.would_enable("bizkit_core::app", &Level::DEBUG), "app debug logs stay");
        assert!(!debug.would_enable("sqlx::query", &Level::DEBUG), "statements are off");
        assert!(debug.would_enable("sqlx::query", &Level::WARN), "slow statements stay");
    }

    #[test]
    fn sqlx_never_logs_above_the_chosen_level() {
        let error = filter(LogLevel::Error);
        assert!(!error.would_enable("sqlx::query", &Level::WARN), "error level hides warnings");
    }
}
