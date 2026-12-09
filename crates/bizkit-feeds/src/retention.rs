//! Age retention: a feed with `retention_days` drops events older than that.
//! Count retention runs in the insert transaction instead.

use std::time::Duration;

use anyhow::Context as _;
use bizkit_core::jobs::{PeriodicCtx, PeriodicHandler};

use crate::store;

const DAY: Duration = Duration::from_hours(24);

/// `feeds.retention`. Readers can see an event up to one interval past its
/// age limit.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AgeRetention;

impl PeriodicHandler for AgeRetention {
    async fn run(&self, cx: PeriodicCtx) -> anyhow::Result<()> {
        let now = cx.platform.now();
        let mut tx = cx.platform.db().write().await?;
        let mut deleted = 0;
        for (feed_id, days) in store::feeds_with_age_retention(&mut tx)
            .await
            .context("listing feeds with retention")?
        {
            let days = u32::try_from(days).unwrap_or(u32::MAX);
            deleted += store::delete_events_before(&mut tx, feed_id, now.minus(DAY * days))
                .await
                .context("deleting aged events")?;
        }
        tx.commit().await?;
        tracing::debug!(deleted, "pruned feed events by age");
        Ok(())
    }
}
