//! In-memory state shared by ingest and reads: who waits for a feed's next
//! event.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use tokio::sync::watch;

use crate::domain::FeedId;

/// Wakes waiting readers.
#[derive(Debug, Default)]
pub(crate) struct Hub {
    waiters: Mutex<HashMap<FeedId, watch::Sender<()>>>,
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
}
