//! A delivery on its way through the checks.

use bizkit_core::Platform;
use bizkit_core::db::ProjectScope;
use http::HeaderMap;

use crate::domain::FeedRow;

/// The request, the feed it is for and the platform, passed together to the
/// steps that check it.
#[derive(Clone, Copy)]
pub(super) struct Delivery<'a> {
    pub platform: &'a Platform,
    pub scope: &'a ProjectScope,
    pub feed: &'a FeedRow,
    pub query: Option<&'a str>,
    /// The raw headers, credentials included.
    pub headers: &'a HeaderMap,
    pub body: &'a [u8],
}
