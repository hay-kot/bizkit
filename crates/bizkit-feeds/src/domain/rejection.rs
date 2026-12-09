//! Rejections: deliveries a feed refused, kept to debug verifier setup.

use std::collections::BTreeMap;

use bizkit_core::id_type;
use bizkit_core::time::UnixMillis;
use serde::Serialize;
use utoipa::ToSchema;

use super::FeedId;

id_type!(RejectionId, "The ID of a recorded rejection.");

/// How many rejections a feed keeps. The oldest go when a newer one is
/// recorded.
pub(crate) const KEEP_REJECTIONS: i64 = 50;

/// The longest reason a rejection keeps. A script chooses its own reason.
const MAX_REASON_CHARS: usize = 500;

/// A rejection to record.
#[derive(Debug)]
pub(crate) struct NewRejection<'a> {
    pub at: UnixMillis,
    pub reason: &'a str,
    pub headers: &'a [(String, String)],
}

/// Cuts `reason` to the length a rejection keeps.
pub(crate) fn cap_reason(reason: &str) -> String {
    reason.chars().take(MAX_REASON_CHARS).collect()
}

/// A refused delivery as the API shows it. It never holds the body.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct FeedRejection {
    /// The rejection ID.
    pub id: RejectionId,
    /// The feed.
    pub feed_id: FeedId,
    /// When the delivery arrived.
    pub at: UnixMillis,
    /// Why it was refused. For a verifier script that failed, how it failed.
    pub reason: String,
    /// The headers an event would have stored, by lowercase name; a repeated
    /// name's values are joined with `, `. Credentials are not kept.
    pub headers: BTreeMap<String, String>,
}

/// A feed's rejections.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct RejectionList {
    /// Newest first, at most 50.
    pub items: Vec<FeedRejection>,
}

/// Joins repeated header names into one value each.
pub(crate) fn header_map(pairs: Vec<(String, String)>) -> BTreeMap<String, String> {
    let mut headers: BTreeMap<String, String> = BTreeMap::new();
    for (name, value) in pairs {
        headers
            .entry(name)
            .and_modify(|joined| {
                joined.push_str(", ");
                joined.push_str(&value);
            })
            .or_insert(value);
    }
    headers
}
