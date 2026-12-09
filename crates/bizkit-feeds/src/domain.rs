//! What feeds are, without storage or HTTP: verifiers, how a delivery turns
//! into an event and the shapes the API shows.

mod event;
mod feed;
mod presets;
mod rejection;
mod script;
mod source;
mod verifier;
mod verify;

pub(crate) use self::event::{
    EVENTS_DEFAULT_LIMIT, EVENTS_MAX_LIMIT, EventId, EventIdSource, EventPage, FeedEvent, NewEvent,
    StoredEvent, captured_headers, content_type_of,
};
pub(crate) use self::feed::{
    DEFAULT_MAX_BODY_BYTES, Feed, FeedId, FeedRow, INGEST_BURST, INGEST_REFILL,
    check_max_body_bytes, check_retention_count, check_retention_days, new_public_key,
};
pub(crate) use self::presets::Preset;
pub(crate) use self::rejection::{
    FeedRejection, KEEP_REJECTIONS, NewRejection, RejectionId, RejectionList, cap_reason,
    header_map,
};
pub(crate) use self::script::{Verdict, event_input, verify_input};
pub(crate) use self::source::{FeedSource, MirroredRecord, SOURCE_VERIFIER};
pub(crate) use self::verifier::{Expanded, Verifier, VerifierInput};
