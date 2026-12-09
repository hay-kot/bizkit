//! The secrets a script may read.

use std::collections::BTreeMap;

use bizkit_core::Platform;
use bizkit_core::db::ProjectScope;

/// A project's secrets as the sandbox takes them.
#[derive(Debug, Default)]
pub(super) struct Loaded {
    pub(super) values: BTreeMap<String, String>,
    /// Names that don't open. Reading one throws, so only scripts that use
    /// it fail.
    pub(super) unreadable: Vec<String>,
}

pub(super) async fn load(platform: &Platform, scope: &ProjectScope) -> anyhow::Result<Loaded> {
    let opened = platform.secrets().open_all(scope).await?;
    let values =
        opened.values.into_iter().map(|(name, value)| (name, value.expose().to_owned())).collect();
    Ok(Loaded { values, unreadable: opened.unreadable })
}
