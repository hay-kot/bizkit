//! Feeds: what a project collects deliveries into.

use bizkit_core::id_type;
use bizkit_core::time::UnixMillis;
use bizkit_core::validate::FieldErrors;
use serde::Serialize;
use utoipa::ToSchema;

use super::{EventIdSource, Verifier};

id_type!(FeedId, "The ID of a feed.");

/// The body size a feed accepts when it says nothing: 1 MiB.
pub(crate) const DEFAULT_MAX_BODY_BYTES: i64 = 1024 * 1024;

/// The largest body size a feed may accept: 8 MiB. Bodies live in SQLite.
pub(crate) const MAX_BODY_BYTES: i64 = 8 * 1024 * 1024;

/// The most days a feed may keep events for.
pub(crate) const MAX_RETENTION_DAYS: i64 = 365;

/// The most events a feed may keep.
pub(crate) const MAX_RETENTION_COUNT: i64 = 1_000_000;

/// How many deliveries a feed takes at once. The limit refills at 60 a
/// minute, which is [`INGEST_BURST`] over [`INGEST_REFILL`].
pub(crate) const INGEST_BURST: u32 = 120;

/// The time the limit takes to refill from empty to [`INGEST_BURST`].
pub(crate) const INGEST_REFILL: std::time::Duration = std::time::Duration::from_secs(120);

/// A feed as stored.
#[derive(Debug, Clone)]
pub(crate) struct FeedRow {
    pub id: FeedId,
    pub name: String,
    pub public_key: String,
    pub enabled: bool,
    pub verifier: Verifier,
    pub event_id_from: Option<EventIdSource>,
    pub max_body_bytes: i64,
    pub retention_days: Option<i64>,
    pub retention_count: Option<i64>,
    pub key_rotated_at: Option<UnixMillis>,
    pub created_at: UnixMillis,
    pub updated_at: UnixMillis,
}

/// A feed as the API shows it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct Feed {
    /// The feed ID.
    pub id: FeedId,
    /// A display name.
    pub name: String,
    /// Whether the ingest URL accepts deliveries. A disabled feed answers 404
    /// there and keeps its events.
    pub enabled: bool,
    /// Where the sender posts deliveries.
    pub ingest_url: String,
    /// How deliveries are verified.
    pub verifier: Verifier,
    /// Where the sender puts its own event ID. A delivery with an ID the feed
    /// already stored is acknowledged and dropped.
    pub event_id_from: Option<EventIdSource>,
    /// The largest body the feed accepts, in bytes.
    pub max_body_bytes: i64,
    /// Events older than this many days are deleted. `null` keeps them.
    pub retention_days: Option<i64>,
    /// Only the newest this many events are kept. `null` keeps them all.
    pub retention_count: Option<i64>,
    /// When the ingest key last changed; `null` for a feed that never rotated.
    pub key_rotated_at: Option<UnixMillis>,
    /// When it was created.
    pub created_at: UnixMillis,
    /// When it last changed.
    pub updated_at: UnixMillis,
}

impl Feed {
    /// `public_url` is the server's public address, or empty for a
    /// path-only ingest URL.
    pub(crate) fn new(row: FeedRow, public_url: &str) -> Self {
        Self {
            ingest_url: format!("{}/in/{}", public_url.trim_end_matches('/'), row.public_key),
            id: row.id,
            name: row.name,
            enabled: row.enabled,
            verifier: row.verifier,
            event_id_from: row.event_id_from,
            max_body_bytes: row.max_body_bytes,
            retention_days: row.retention_days,
            retention_count: row.retention_count,
            key_rotated_at: row.key_rotated_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

/// Checks a requested body size.
pub(crate) fn check_max_body_bytes(errors: &mut FieldErrors, field: &str, value: i64) {
    if !(1..=MAX_BODY_BYTES).contains(&value) {
        errors.add(field, format!("must be 1 to {MAX_BODY_BYTES} bytes (8 MiB)"));
    }
}

/// Checks a requested retention in days.
pub(crate) fn check_retention_days(errors: &mut FieldErrors, field: &str, value: i64) {
    if !(1..=MAX_RETENTION_DAYS).contains(&value) {
        errors.add(field, format!("must be 1 to {MAX_RETENTION_DAYS} days"));
    }
}

/// Checks a requested retention in events.
pub(crate) fn check_retention_count(errors: &mut FieldErrors, field: &str, value: i64) {
    if !(1..=MAX_RETENTION_COUNT).contains(&value) {
        errors.add(field, format!("must be 1 to {MAX_RETENTION_COUNT} events"));
    }
}

/// A new ingest key: 128 random bits as hex. The key is the only thing
/// between the internet and an unverified feed, so it comes from the OS
/// random source.
pub(crate) fn new_public_key() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_keys_are_long_and_distinct() {
        let (a, b) = (new_public_key(), new_public_key());
        assert_eq!(a.len(), 32, "128 bits as hex");
        assert_ne!(a, b, "random");
    }

    #[test]
    fn body_sizes_stay_between_one_byte_and_eight_mebibytes() {
        let mut errors = FieldErrors::default();
        for ok in [1, DEFAULT_MAX_BODY_BYTES, MAX_BODY_BYTES] {
            check_max_body_bytes(&mut errors, "n", ok);
        }
        assert!(errors.is_empty(), "inside the range");
        for bad in [0, -1, MAX_BODY_BYTES + 1] {
            check_max_body_bytes(&mut errors, "n", bad);
        }
        assert_eq!(errors.as_map()["n"].len(), 3, "outside the range");
    }
}
