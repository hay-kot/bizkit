//! Command-line interface definition and the context commands share.

#[cfg(feature = "test-hooks")]
pub(crate) mod dev;
pub(crate) mod healthcheck;
pub(crate) mod openapi;
pub(crate) mod serve;

use std::future::Future;
use std::path::PathBuf;

use anyhow::Context as _;
use bizkit_core::Config;
use clap::{Args, Parser, Subcommand, ValueEnum};
use tracing_subscriber::filter::LevelFilter;

#[derive(Debug, Parser)]
#[command(name = "bizkit", version = bizkit_core::build_info::VERSION, about, long_about = None)]
pub(crate) struct Cli {
    #[command(flatten)]
    pub(crate) global: GlobalArgs,

    #[command(subcommand)]
    pub(crate) command: Command,
}

/// Flags shared by every command.
#[derive(Debug, Args)]
pub(crate) struct GlobalArgs {
    /// Log level
    #[arg(long, env = "LOG_LEVEL", value_enum, default_value_t, global = true)]
    pub(crate) log_level: LogLevel,

    /// Disable colored output
    #[arg(long, env = "NO_COLOR", value_parser = clap::builder::FalseyValueParser::new(), global = true)]
    pub(crate) no_color: bool,

    /// Path to the YAML config file; a file that doesn't exist gives the defaults
    #[arg(long, env = "CONFIG_FILE", global = true)]
    pub(crate) config: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Serve the API and MCP endpoint
    Serve(serve::Args),
    /// Print the OpenAPI document as JSON
    Openapi,
    /// Ask a running server whether it is healthy, for container health checks
    Healthcheck(healthcheck::Args),
    /// Sample data for development and end-to-end tests
    #[cfg(feature = "test-hooks")]
    Dev(dev::Args),
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum LogLevel {
    Trace,
    Debug,
    #[default]
    Info,
    Warn,
    Error,
}

impl From<LogLevel> for LevelFilter {
    fn from(level: LogLevel) -> Self {
        match level {
            LogLevel::Trace => Self::TRACE,
            LogLevel::Debug => Self::DEBUG,
            LogLevel::Info => Self::INFO,
            LogLevel::Warn => Self::WARN,
            LogLevel::Error => Self::ERROR,
        }
    }
}

/// What every command can reach.
#[derive(Debug, Default)]
pub(crate) struct Context {
    config_path: Option<PathBuf>,
}

impl Context {
    pub(crate) const fn new(config_path: Option<PathBuf>) -> Self {
        Self { config_path }
    }

    /// The config file, read when a command asks, so `openapi` works without
    /// one.
    pub(crate) fn config(&self) -> anyhow::Result<Config> {
        self.config_path.as_deref().map_or_else(|| Ok(Config::default()), Config::read)
    }
}

/// Runs an async command on a fresh multi-thread runtime, so `main` stays
/// synchronous and keeps its error and exit-code handling.
pub(crate) fn block_on<T>(future: impl Future<Output = anyhow::Result<T>>) -> anyhow::Result<T> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("starting the async runtime")?
        .block_on(future)
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory as _;

    use super::*;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn without_a_path_the_config_is_the_defaults() {
        assert_eq!(Context::new(None).config().unwrap(), Config::default(), "defaults");
    }

    #[test]
    fn a_missing_config_file_gives_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::new(Some(dir.path().join("missing.yaml")));
        assert_eq!(ctx.config().unwrap(), Config::default(), "missing file");
    }

    #[test]
    fn a_config_file_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(&path, "listen: 127.0.0.1:9\n").unwrap();
        assert_eq!(Context::new(Some(path)).config().unwrap().listen.port(), 9, "listen");
    }
}
