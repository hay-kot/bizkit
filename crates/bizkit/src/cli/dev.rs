//! The `dev` commands: sample data for development and end-to-end tests.
//! Compiled only with the `test-hooks` feature.

use std::io::Write;
use std::path::PathBuf;

use anyhow::Context as _;
use bizkit_core::db::Db;
use bizkit_core::seed;
use bizkit_core::time::{Clock as _, SystemClock};
use clap::{Subcommand, ValueEnum};

use super::Context;
use super::block_on;
use crate::modules::modules;

#[derive(Debug, clap::Args)]
pub(crate) struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Add a persona's sample rows and print their IDs and secrets as JSON
    Seed(SeedArgs),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
enum Persona {
    /// A workspace with an admin, a member, a project, two tokens and an invite
    #[default]
    Team,
    /// The team, plus a form and a feed with their scripts
    Demo,
}

#[derive(Debug, clap::Args)]
struct SeedArgs {
    /// Which sample data to add
    #[arg(long, value_enum, default_value_t)]
    persona: Persona,

    /// Names the rows, so runs don't collide: 1 to 31 characters of a-z, 0-9 and -
    #[arg(long)]
    ns: String,

    /// Where the database lives [default: from the config file, then ./data]
    #[arg(long, env = "BIZKIT_DATA_DIR")]
    data_dir: Option<PathBuf>,
}

pub(crate) fn run(args: &Args, ctx: &Context, out: &mut impl Write) -> anyhow::Result<()> {
    match &args.command {
        Command::Seed(seed_args) => run_seed(seed_args, ctx, out),
    }
}

/// Writes rows to the database a server may be using: SQLite serializes the
/// writers, so it works while `serve` runs.
fn run_seed(args: &SeedArgs, ctx: &Context, out: &mut impl Write) -> anyhow::Result<()> {
    let mut config = ctx.config()?;
    if let Some(data_dir) = &args.data_dir {
        config.data_dir.clone_from(data_dir);
    }
    block_on(async {
        std::fs::create_dir_all(&config.data_dir)
            .with_context(|| format!("creating {}", config.data_dir.display()))?;
        let db = Db::open(&config.data_dir.join("bizkit.db")).await?;
        db.migrate(bizkit_core::migrators(&modules())).await?;
        let now = SystemClock.now();
        let json = match args.persona {
            Persona::Team => {
                let manifest = seed::team(&db, &config, now, &args.ns).await?;
                serde_json::to_string_pretty(&manifest)
            }
            Persona::Demo => {
                let manifest = seed::demo(&db, &config, now, &args.ns, &modules()).await?;
                serde_json::to_string_pretty(&manifest)
            }
        }
        .context("writing the manifest")?;
        db.close().await;
        writeln!(out, "{json}")?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    fn seed_into(dir: &tempfile::TempDir, ns: &str) -> anyhow::Result<Value> {
        seed_persona(dir, Persona::Team, ns)
    }

    fn seed_persona(dir: &tempfile::TempDir, persona: Persona, ns: &str) -> anyhow::Result<Value> {
        let args =
            SeedArgs { persona, ns: ns.to_owned(), data_dir: Some(dir.path().to_path_buf()) };
        let mut out = Vec::new();
        run_seed(&args, &Context::default(), &mut out)?;
        Ok(serde_json::from_slice(&out)?)
    }

    #[test]
    fn seeds_a_team_and_prints_the_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = seed_into(&dir, "a1").unwrap();
        assert_eq!(manifest["admin"]["email"], "admin-a1@bizkit.test");
        assert_eq!(manifest["member"]["email"], "member-a1@bizkit.test");
        assert_eq!(manifest["workspace"]["slug"], "team-a1");
        assert!(manifest["read_token"]["secret"].as_str().unwrap().starts_with("bk_"));
        assert!(manifest["write_token"]["secret"].as_str().unwrap().starts_with("bk_"));
        assert!(manifest["invite"]["url"].as_str().unwrap().contains("/invite/"));
        assert!(manifest["project"]["id"].is_string());
    }

    #[test]
    fn the_team_persona_adds_no_module_rows() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = seed_into(&dir, "t1").unwrap();
        assert!(manifest.get("modules").is_none());
    }

    #[test]
    fn the_demo_persona_adds_a_form_a_feed_and_their_scripts() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = seed_persona(&dir, Persona::Demo, "d1").unwrap();
        assert_eq!(manifest["workspace"]["slug"], "team-d1", "the team keys stay at the top");
        let sections: Vec<_> = manifest["modules"].as_object().unwrap().keys().collect();
        assert_eq!(sections, ["feeds", "forms", "scripts"]);
        assert_eq!(manifest["modules"]["scripts"]["scripts"].as_array().unwrap().len(), 3);
        let repeat = seed_persona(&dir, Persona::Demo, "d1").unwrap_err();
        assert!(format!("{repeat:#}").contains("seeded before"), "{repeat:#}");
    }

    #[test]
    fn namespaces_do_not_collide_and_a_repeat_fails() {
        let dir = tempfile::tempdir().unwrap();
        seed_into(&dir, "one").unwrap();
        seed_into(&dir, "two").unwrap();
        let err = seed_into(&dir, "one").unwrap_err();
        assert!(format!("{err:#}").contains("seeded before"), "{err:#}");
        let bad = seed_into(&dir, "Bad NS").unwrap_err();
        assert!(format!("{bad:#}").contains("namespace"), "{bad:#}");
    }
}
