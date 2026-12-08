//! Running migrations from core and every module against one database.

use std::collections::BTreeMap;

use anyhow::{Context as _, bail};
use sqlx::SqlitePool;
use sqlx::migrate::Migrator;

/// A migrator and the crate it belongs to, so a version clash can name both
/// sides.
#[derive(Debug)]
pub struct Owned {
    /// The core or module name.
    pub owner: &'static str,
    /// The crate's migrations.
    pub migrator: Migrator,
}

impl Owned {
    /// Pairs `migrator` with its `owner`.
    #[must_use]
    pub const fn new(owner: &'static str, migrator: Migrator) -> Self {
        Self { owner, migrator }
    }
}

/// Fails when two migrators hold a migration with the same version.
///
/// Core and every module share one `_sqlx_migrations` table, so a shared
/// version would make the second crate's migration look already applied.
///
/// # Errors
///
/// Names the version and both owners.
pub fn check_unique_versions(migrators: &[Owned]) -> anyhow::Result<()> {
    let mut seen: BTreeMap<i64, &'static str> = BTreeMap::new();
    for owned in migrators {
        for migration in owned.migrator.iter() {
            if let Some(first) = seen.insert(migration.version, owned.owner) {
                bail!(
                    "migration version {} exists in both {first} and {}: versions must be unique across crates",
                    migration.version,
                    owned.owner
                );
            }
        }
    }
    Ok(())
}

/// Runs each migrator in the order given, which puts core first.
///
/// Each one ignores applied versions it doesn't know, because every crate's
/// migrations live in the same `_sqlx_migrations` table.
///
/// # Errors
///
/// When two migrators share a version, a migration fails, or a recorded
/// migration's checksum changed.
pub async fn run_migrations(pool: &SqlitePool, migrators: Vec<Owned>) -> anyhow::Result<()> {
    check_unique_versions(&migrators)?;
    for Owned { owner, mut migrator } in migrators {
        migrator.set_ignore_missing(true);
        migrator.run(pool).await.with_context(|| format!("running {owner} migrations"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sqlx::Row as _;

    use super::*;
    use crate::db::Db;

    async fn migrator(dir: &Path, files: &[(&str, &str)]) -> Migrator {
        for (name, sql) in files {
            std::fs::write(dir.join(name), sql).unwrap();
        }
        Migrator::new(dir).await.unwrap()
    }

    async fn tables(db: &Db) -> Vec<String> {
        sqlx::query("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE '\\_sqlx%' ESCAPE '\\' ORDER BY name")
            .fetch_all(db.read())
            .await
            .unwrap()
            .iter()
            .map(|row| row.get::<String, _>("name"))
            .collect()
    }

    #[tokio::test]
    async fn runs_each_crate_and_tolerates_the_others_versions() {
        let dir = tempfile::tempdir().unwrap();
        let (core_dir, forms_dir) = (dir.path().join("core"), dir.path().join("forms"));
        std::fs::create_dir_all(&core_dir).unwrap();
        std::fs::create_dir_all(&forms_dir).unwrap();
        let core =
            migrator(&core_dir, &[("20260101000000_a.sql", "CREATE TABLE a (id TEXT) STRICT;")])
                .await;
        let forms =
            migrator(&forms_dir, &[("20260102000000_b.sql", "CREATE TABLE b (id TEXT) STRICT;")])
                .await;
        let db = Db::open(&dir.path().join("test.db")).await.unwrap();

        db.migrate(vec![Owned::new("core", core), Owned::new("forms", forms)]).await.unwrap();
        assert_eq!(tables(&db).await, ["a", "b"], "both crates migrated");

        let core_again = Migrator::new(core_dir.as_path()).await.unwrap();
        db.migrate(vec![Owned::new("core", core_again)]).await.unwrap();
        assert_eq!(tables(&db).await, ["a", "b"], "a rerun ignores the other crate's version");
    }

    #[tokio::test]
    async fn a_shared_version_fails_before_anything_runs() {
        let dir = tempfile::tempdir().unwrap();
        let (one, two) = (dir.path().join("one"), dir.path().join("two"));
        std::fs::create_dir_all(&one).unwrap();
        std::fs::create_dir_all(&two).unwrap();
        let first =
            migrator(&one, &[("20260101000000_a.sql", "CREATE TABLE a (id TEXT) STRICT;")]).await;
        let second =
            migrator(&two, &[("20260101000000_b.sql", "CREATE TABLE b (id TEXT) STRICT;")]).await;
        let db = Db::open(&dir.path().join("test.db")).await.unwrap();

        let err = db
            .migrate(vec![Owned::new("core", first), Owned::new("forms", second)])
            .await
            .unwrap_err();
        insta::assert_snapshot!(format!("{err:#}"), @"migration version 20260101000000 exists in both core and forms: versions must be unique across crates");
        assert!(tables(&db).await.is_empty(), "nothing ran");
    }

    #[tokio::test]
    async fn a_failing_migration_names_its_owner() {
        let dir = tempfile::tempdir().unwrap();
        let broken = migrator(dir.path(), &[("20260101000000_a.sql", "NOT SQL;")]).await;
        let db_dir = tempfile::tempdir().unwrap();
        let db = Db::open(&db_dir.path().join("test.db")).await.unwrap();
        let err = db.migrate(vec![Owned::new("forms", broken)]).await.unwrap_err();
        assert!(format!("{err:#}").starts_with("running forms migrations"), "owner named: {err:#}");
    }
}
