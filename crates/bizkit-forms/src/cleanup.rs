//! Periodic maintenance.

use anyhow::Context as _;
use bizkit_core::jobs::{PeriodicCtx, PeriodicHandler};

use crate::store;

/// `forms.challenge_cleanup`. A used challenge is useless once it expires,
/// because the proof itself is refused then. The row only has to stay until
/// that moment.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChallengeCleanup;

impl PeriodicHandler for ChallengeCleanup {
    async fn run(&self, cx: PeriodicCtx) -> anyhow::Result<()> {
        let mut tx = cx.platform.db().write().await?;
        let deleted = store::delete_expired(&mut tx, cx.platform.now())
            .await
            .context("deleting expired challenges")?;
        tx.commit().await?;
        tracing::debug!(deleted, "deleted expired form challenges");
        Ok(())
    }
}
