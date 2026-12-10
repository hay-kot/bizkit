//! Deletes expired sessions, sign-in attempts and email keys.

use anyhow::Context as _;

use super::{email_keys, flows, session};
use crate::jobs::{PeriodicCtx, PeriodicHandler};

/// `core.auth_sweep`. Expired rows are already refused on use, so the sweep
/// only keeps the tables small.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AuthSweep;

impl PeriodicHandler for AuthSweep {
    async fn run(&self, cx: PeriodicCtx) -> anyhow::Result<()> {
        let now = cx.platform.now();
        let mut tx = cx.platform.db().write().await?;
        session::sweep(&mut tx, now).await.context("deleting expired sessions")?;
        flows::sweep(&mut tx, now).await.context("deleting expired sign-in attempts")?;
        email_keys::sweep(&mut tx, now).await.context("deleting expired email sign-in keys")?;
        tx.commit().await
    }
}
