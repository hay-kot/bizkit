//! The bizkit binary.

use std::process::ExitCode;

use clap::Parser;

/// A small self-hosted hub for forms and webhook feeds.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli;

fn main() -> ExitCode {
    let _cli = Cli::parse();
    ExitCode::SUCCESS
}
