//! When a feed's events expire.

use std::time::Duration;

use bizkit_core::time::UnixMillis;

use crate::domain::FeedRow;
use crate::hub::Hub;

const DAY: Duration = Duration::from_hours(24);

/// The time before which the feed's events are due for deletion, if the feed
/// keeps events by age and is due for a prune. At most once a minute per
/// feed: ingest and reads both ask, and neither should pay for it each time.
///
/// Age pruning is opportunistic because periodic jobs are not built yet
/// (t-u0ih830z). Count pruning needs no schedule: it runs in the insert
/// transaction.
pub(crate) fn expiry_due(hub: &Hub, feed: &FeedRow, now: UnixMillis) -> Option<UnixMillis> {
    let days = u64::try_from(feed.retention_days?).ok()?;
    hub.claim_age_prune(feed.id, now)
        .then(|| now.minus(DAY * u32::try_from(days).unwrap_or(u32::MAX)))
}
