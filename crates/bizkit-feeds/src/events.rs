//! The events feeds publishes.

use bizkit_core::db::ProjectScope;
use bizkit_core::jobs::Event;
use serde::{Deserialize, Serialize};

use crate::domain::FeedId;

/// Published in the insert transaction of each stored event. A delivery the
/// feed already held, a rejected one and a handshake publish nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EventReceived {
    /// The feed's project.
    pub scope: ProjectScope,
    /// The feed.
    pub feed_id: FeedId,
    /// The new event's position in the feed.
    pub seq: i64,
}

impl Event for EventReceived {
    const NAME: &'static str = "feeds.event_received";
}
