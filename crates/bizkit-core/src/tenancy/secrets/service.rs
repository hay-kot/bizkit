//! What modules use: seal on write, open on read.

use std::collections::BTreeMap;

use anyhow::Context as _;

use super::domain::{SecretInfo, SecretValue, aad};
use super::store;
use crate::db::{Db, ProjectScope};
use crate::secrets::Secrets;
use crate::time::UnixMillis;

/// What [`ProjectSecrets::open_all`] found.
#[derive(Debug, Default)]
pub struct OpenedSecrets {
    /// The secrets that opened, by name.
    pub values: BTreeMap<String, SecretValue>,
    /// The names of the secrets that did not open.
    pub unreadable: Vec<String>,
}

/// A project's secrets. Get it from [`crate::Platform::secrets`].
#[derive(Debug, Clone)]
pub struct ProjectSecrets {
    db: Db,
    cipher: Secrets,
}

impl ProjectSecrets {
    pub(crate) const fn new(db: Db, cipher: Secrets) -> Self {
        Self { db, cipher }
    }

    /// The opened value of `name`, or `None` when the project has no such
    /// secret.
    ///
    /// # Errors
    ///
    /// When the database fails or the stored value doesn't open: another
    /// key sealed it, or the row was changed. The error names the secret,
    /// never its value.
    pub async fn get(
        &self,
        scope: &ProjectScope,
        name: &str,
    ) -> anyhow::Result<Option<SecretValue>> {
        let Some(sealed) = store::get_sealed(&self.db, scope, name).await? else {
            return Ok(None);
        };
        self.open(scope, name, &sealed).map(Some)
    }

    /// Every secret of the project, opened, by name.
    ///
    /// # Errors
    ///
    /// As [`ProjectSecrets::get`], for the first value that fails to open.
    pub async fn get_all(
        &self,
        scope: &ProjectScope,
    ) -> anyhow::Result<BTreeMap<String, SecretValue>> {
        let rows = store::all_sealed(&self.db, scope).await?;
        rows.into_iter()
            .map(|(name, sealed)| {
                let value = self.open(scope, &name, &sealed)?;
                Ok((name, value))
            })
            .collect()
    }

    /// Every secret of the project that opens, plus the names of the ones
    /// that don't. A secret sealed under another key must not stop scripts
    /// that never read it, so this keeps going where [`ProjectSecrets::get_all`]
    /// fails.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub async fn open_all(&self, scope: &ProjectScope) -> anyhow::Result<OpenedSecrets> {
        let rows = store::all_sealed(&self.db, scope).await?;
        let mut opened = OpenedSecrets::default();
        for (name, sealed) in rows {
            match self.open(scope, &name, &sealed) {
                Ok(value) => {
                    opened.values.insert(name, value);
                }
                Err(err) => {
                    tracing::warn!(secret = %name, "a project secret does not open: {err:#}");
                    opened.unreadable.push(name);
                }
            }
        }
        Ok(opened)
    }

    fn open(&self, scope: &ProjectScope, name: &str, sealed: &[u8]) -> anyhow::Result<SecretValue> {
        let bytes = self
            .cipher
            .open(sealed, &aad(scope, name))
            .with_context(|| format!("opening secret {name}"))?;
        let text = String::from_utf8(bytes)
            .map_err(|_| anyhow::anyhow!("secret {name} is not valid UTF-8"))?;
        Ok(SecretValue::new(text))
    }

    pub(super) fn seal(
        &self,
        scope: &ProjectScope,
        name: &str,
        value: &str,
    ) -> anyhow::Result<Vec<u8>> {
        self.cipher.seal(value.as_bytes(), &aad(scope, name))
    }

    pub(super) async fn list(&self, scope: &ProjectScope) -> sqlx::Result<Vec<SecretInfo>> {
        store::list(&self.db, scope).await
    }

    /// Seals and stores a value in an open write transaction.
    pub(super) async fn put(
        &self,
        conn: &mut sqlx::SqliteConnection,
        scope: &ProjectScope,
        (name, value): (&str, &str),
        now: UnixMillis,
    ) -> anyhow::Result<SecretInfo> {
        let sealed = self.seal(scope, name, value)?;
        Ok(store::put(conn, scope, name, &sealed, now).await?)
    }

    pub(super) async fn delete(
        &self,
        conn: &mut sqlx::SqliteConnection,
        scope: &ProjectScope,
        name: &str,
    ) -> sqlx::Result<bool> {
        store::delete(conn, scope, name).await
    }
}
