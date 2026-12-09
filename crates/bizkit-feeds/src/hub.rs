//! In-memory state shared by ingest and reads: who waits for a feed's next
//! event, and when a feed was last pruned by age.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use bizkit_core::time::UnixMillis;
use tokio::sync::watch;

use crate::domain::FeedId;

/// How often a feed is pruned by age, at most. Pruning runs on ingest and on
/// reads, so a quiet feed costs nothing.
const AGE_PRUNE_EVERY: Duration = Duration::from_secs(60);

/// Wakes waiting readers and rate-limits age pruning.
///
/// Age pruning is opportunistic because periodic jobs do not exist yet
/// (t-u0ih830z). A feed nobody touches keeps expired events until someone
/// reads or writes it, which no reader can tell apart from pruning.
#[derive(Debug, Default)]
pub(crate) struct Hub {
    waiters: Mutex<HashMap<FeedId, watch::Sender<()>>>,
    pruned_at: Mutex<HashMap<FeedId, UnixMillis>>,
}

impl Hub {
    /// A receiver that sees every [`Hub::notify`] from now on. Subscribe
    /// before reading the events, so one that lands in between is not missed.
    pub(crate) fn subscribe(&self, feed_id: FeedId) -> watch::Receiver<()> {
        let mut waiters = self.waiters.lock().unwrap_or_else(PoisonError::into_inner);
        waiters.entry(feed_id).or_insert_with(|| watch::channel(()).0).subscribe()
    }

    /// Wakes the readers waiting on the feed. Call it after the insert
    /// commits.
    pub(crate) fn notify(&self, feed_id: FeedId) {
        let mut waiters = self.waiters.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(sender) = waiters.get(&feed_id) else { return };
        sender.send_replace(());
        if sender.receiver_count() == 0 {
            waiters.remove(&feed_id);
        }
    }

    /// True when the feed is due for an age prune at `now`; the caller must
    /// then prune.
    pub(crate) fn claim_age_prune(&self, feed_id: FeedId, now: UnixMillis) -> bool {
        let mut pruned_at = self.pruned_at.lock().unwrap_or_else(PoisonError::into_inner);
        let due = pruned_at.get(&feed_id).is_none_or(|last| *last <= now.minus(AGE_PRUNE_EVERY));
        if due {
            pruned_at.insert(feed_id, now);
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn notify_wakes_a_subscriber_and_forgets_feeds_nobody_waits_on() {
        let hub = Hub::default();
        let feed = FeedId::new();
        let mut rx = hub.subscribe(feed);
        hub.notify(feed);
        rx.changed().await.unwrap();
        drop(rx);
        hub.notify(feed);
        assert!(hub.waiters.lock().unwrap().is_empty(), "no receivers, no entry");
    }

    #[test]
    fn age_pruning_is_due_once_a_minute() {
        let hub = Hub::default();
        let feed = FeedId::new();
        assert!(hub.claim_age_prune(feed, UnixMillis(1_000_000)), "first time");
        assert!(!hub.claim_age_prune(feed, UnixMillis(1_030_000)), "30 s later");
        assert!(hub.claim_age_prune(feed, UnixMillis(1_060_000)), "a minute later");
        assert!(hub.claim_age_prune(FeedId::new(), UnixMillis(1_000_000)), "another feed");
    }
}
