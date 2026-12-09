//! What feeds are, without storage or HTTP: verifiers, how a delivery turns
//! into an event and the shapes the API shows.

mod event;
mod feed;
mod presets;
mod verifier;
mod verify;

pub(crate) use self::event::{
    EVENTS_DEFAULT_LIMIT, EVENTS_MAX_LIMIT, EventId, EventIdSource, EventPage, FeedEvent, NewEvent,
    StoredEvent, captured_headers, content_type_of,
};
pub(crate) use self::feed::{
    DEFAULT_MAX_BODY_BYTES, Feed, FeedId, FeedRow, check_max_body_bytes, new_public_key,
};
pub(crate) use self::verifier::{Expanded, Verifier, VerifierInput};
