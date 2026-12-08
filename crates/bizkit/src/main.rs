//! The bizkit binary: process concerns only. Parsing, logging, error
//! reporting and the exit code live here; everything else is a command.

mod cli;
mod logging;
mod modules;

use std::io::{self, IsTerminal as _};
use std::process::ExitCode;

use clap::Parser as _;

use crate::cli::{Cli, Command, Context};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let color = !cli.global.no_color && io::stderr().is_terminal();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            report(&err, color);
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<()> {
    logging::init(cli.global.log_level, !cli.global.no_color)?;
    let ctx = Context::new(cli.global.config);
    let mut out = io::stdout().lock();
    match cli.command {
        Command::Serve(args) => cli::serve::run(&args, &ctx, &mut out),
        Command::Openapi => cli::openapi::run(&mut out),
        Command::Healthcheck(args) => cli::healthcheck::run(&args, &ctx, &mut out),
        #[cfg(feature = "test-hooks")]
        Command::Dev(args) => cli::dev::run(&args, &ctx, &mut out),
    }
}

/// Writes `err` and its causes to stderr as `error: <message>: <cause>`.
fn report(err: &anyhow::Error, color: bool) {
    // Nothing useful remains to do if stderr itself is gone.
    let _ignored = write_report(&mut io::stderr().lock(), err, color);
}

fn write_report(out: &mut impl io::Write, err: &anyhow::Error, color: bool) -> io::Result<()> {
    let (red, reset) = if color { ("\x1b[1;31m", "\x1b[0m") } else { ("", "") };
    writeln!(out, "{red}error:{reset} {err:#}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_prints_the_error_and_its_causes() {
        let err = anyhow::anyhow!("file not found").context("loading config");
        let mut out = Vec::new();
        write_report(&mut out, &err, false).unwrap();
        insta::assert_snapshot!(
            String::from_utf8(out).unwrap(),
            @"error: loading config: file not found"
        );
    }

    #[test]
    fn report_colors_the_label_on_a_terminal() {
        let mut out = Vec::new();
        write_report(&mut out, &anyhow::anyhow!("boom"), true).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "\x1b[1;31merror:\x1b[0m boom\n", "colored");
    }
}
