//! Events: the deliveries a feed stored, and how a delivery becomes one.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bizkit_core::id_type;
use bizkit_core::time::UnixMillis;
use bizkit_core::validate::FieldErrors;
use http::HeaderMap;
use http::header::CONTENT_TYPE;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::rejection::header_map;

id_type!(EventId, "The ID of a feed event.");

/// The most headers an event keeps.
const MAX_HEADERS: usize = 100;

/// Longer header values are dropped, not cut, so a consumer that re-verifies
/// a signature never sees an altered header.
const HEADER_CHARS: usize = 4096;

/// The longest provider event ID the feed keeps. Longer ones count as none.
const MAX_PROVIDER_ID_CHARS: usize = 200;

/// The events one page may hold.
pub(crate) const EVENTS_MAX_LIMIT: u32 = 500;

/// The events a page holds when the request says nothing.
pub(crate) const EVENTS_DEFAULT_LIMIT: u32 = 100;

/// Credentials, hop-by-hop headers and the request ID this server adds.
/// Never stored.
const DROPPED_HEADERS: &[&str] = &[
    "authorization",
    "cookie",
    "proxy-authorization",
    "host",
    "connection",
    "content-length",
    "transfer-encoding",
    "keep-alive",
    "upgrade",
    "te",
    "trailer",
    "proxy-connection",
    "x-request-id",
];

/// Where a sender puts its own ID for a delivery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EventIdSource {
    /// A request header, such as `X-GitHub-Delivery`.
    Header(String),
    /// A JSON pointer into the body, such as `/id`.
    Pointer(String),
}

impl EventIdSource {
    /// Records every problem under `field`.
    pub(crate) fn check(&self, errors: &mut FieldErrors, field: &str) {
        match self {
            Self::Header(name) => {
                if http::HeaderName::from_bytes(name.as_bytes()).is_err() {
                    errors.add(format!("{field}.header"), "must be a valid HTTP header name");
                }
            }
            Self::Pointer(pointer) => {
                if !pointer.starts_with('/') {
                    errors.add(format!("{field}.pointer"), "must be a JSON pointer such as /id");
                }
            }
        }
    }

    /// The sender's ID for this delivery, if it carries one.
    pub(crate) fn extract(&self, headers: &HeaderMap, body: &[u8]) -> Option<String> {
        let found = match self {
            Self::Header(name) => headers.get(name.as_str())?.to_str().ok()?.trim().to_owned(),
            Self::Pointer(pointer) => {
                let json: serde_json::Value = serde_json::from_slice(body).ok()?;
                match json.pointer(pointer)? {
                    serde_json::Value::String(text) => text.clone(),
                    serde_json::Value::Number(number) => number.to_string(),
                    serde_json::Value::Null
                    | serde_json::Value::Bool(_)
                    | serde_json::Value::Array(_)
                    | serde_json::Value::Object(_) => return None,
                }
            }
        };
        usable_provider_id(found)
    }
}

/// `id` unless it is empty or too long to keep.
pub(crate) fn usable_provider_id(id: String) -> Option<String> {
    (!id.is_empty() && id.chars().count() <= MAX_PROVIDER_ID_CHARS).then_some(id)
}

/// How an event's body is spelled in the API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BodyEncoding {
    /// The body is UTF-8 text, as is.
    Utf8,
    /// The body is not UTF-8, so `body` is its base64.
    Base64,
}

/// An event as stored.
#[derive(Debug, Clone)]
pub(crate) struct StoredEvent {
    pub seq: i64,
    pub id: EventId,
    pub received_at: UnixMillis,
    pub origin: String,
    pub method: String,
    pub query: Option<String>,
    pub headers: Vec<(String, String)>,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
    pub provider_event_id: Option<String>,
    pub verified_by: String,
}

/// An event to store. Its `seq` comes from the feed when it is inserted.
#[derive(Debug)]
pub(crate) struct NewEvent<'a> {
    pub id: EventId,
    pub received_at: UnixMillis,
    /// `http`, or the source that captured the record, such as `forms.form:<id>`.
    pub origin: &'a str,
    pub method: &'a str,
    pub query: Option<&'a str>,
    pub headers: &'a [(String, String)],
    pub content_type: Option<&'a str>,
    pub body: &'a [u8],
    pub provider_event_id: Option<&'a str>,
    pub verified_by: &'a str,
}

/// An event as the API shows it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct FeedEvent {
    /// The position in the feed. Starts at 1 and has no gaps.
    pub seq: i64,
    /// The event ID.
    pub id: EventId,
    /// When the feed received the delivery.
    pub received_at: UnixMillis,
    /// Where the event came from: `http` for a delivery, or the source that
    /// captured the record, such as `forms.form:<id>`, for a mirrored one.
    pub origin: String,
    /// The HTTP method of the delivery. A mirrored record says `POST`.
    pub method: String,
    /// The raw query string, if any.
    pub query: Option<String>,
    /// The stored headers by lowercase name; a repeated name's values are
    /// joined with `, `. Credentials and hop-by-hop headers are not kept.
    pub headers: BTreeMap<String, String>,
    /// The `Content-Type` header, if any.
    pub content_type: Option<String>,
    /// The raw body: UTF-8 text, or base64 when `body_encoding` says so.
    pub body: String,
    /// How `body` is spelled.
    pub body_encoding: BodyEncoding,
    /// The sender's own ID for the delivery, if the feed knows where to look.
    pub provider_event_id: Option<String>,
    /// What vouched for the delivery: `none` or `hmac_body:<SECRET_NAME>`.
    /// A mirrored record says `source`: the platform captured it itself.
    pub verified_by: String,
}

impl From<StoredEvent> for FeedEvent {
    fn from(stored: StoredEvent) -> Self {
        let headers = header_map(stored.headers);
        let (body, body_encoding) = match String::from_utf8(stored.body) {
            Ok(text) => (text, BodyEncoding::Utf8),
            Err(err) => (STANDARD.encode(err.into_bytes()), BodyEncoding::Base64),
        };
        Self {
            seq: stored.seq,
            id: stored.id,
            received_at: stored.received_at,
            origin: stored.origin,
            method: stored.method,
            query: stored.query,
            headers,
            content_type: stored.content_type,
            body,
            body_encoding,
            provider_event_id: stored.provider_event_id,
            verified_by: stored.verified_by,
        }
    }
}

/// One page of a feed's events.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct EventPage {
    /// The events after the requested position, oldest first.
    pub items: Vec<FeedEvent>,
    /// The last returned `seq`, or `after` when the page is empty. Pass it as
    /// the next `after`.
    pub next_cursor: i64,
    /// The `seq` of the oldest stored event, `null` when the feed has none.
    /// Pruned events no longer count.
    pub oldest_seq: Option<i64>,
    /// True when more events wait past this page.
    pub more: bool,
    /// With `cursor=stored`: the cursor the read started from, 0 when the
    /// caller has none. Left out otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<i64>,
}

/// The headers worth keeping, as lowercase `[name, value]` pairs in arrival
/// order. Drops credentials, hop-by-hop headers, values that aren't UTF-8 or
/// are over 4 KiB, and everything past the first 100.
pub(crate) fn captured_headers(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .filter(|(name, _)| !DROPPED_HEADERS.contains(&name.as_str()))
        .filter_map(|(name, value)| {
            let value = value.to_str().ok().filter(|v| v.len() <= HEADER_CHARS)?;
            Some((name.as_str().to_owned(), value.to_owned()))
        })
        .take(MAX_HEADERS)
        .collect()
}

/// The `Content-Type` of a delivery, when it is UTF-8 and of a sane size.
pub(crate) fn content_type_of(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(CONTENT_TYPE)?.to_str().ok()?;
    (value.len() <= HEADER_CHARS).then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use http::{HeaderName, HeaderValue};

    use super::*;

    fn map(pairs: &[(&str, &[u8])]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.append(
                HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_bytes(value).unwrap(),
            );
        }
        headers
    }

    #[test]
    fn credentials_and_hop_headers_are_dropped_and_names_are_lowercase() {
        let headers = map(&[
            ("Authorization", b"Bearer secret"),
            ("Cookie", b"session=1"),
            ("Host", b"example.com"),
            ("Content-Length", b"3"),
            ("X-Request-Id", b"abc"),
            ("X-Hub-Signature-256", b"sha256=00"),
            ("X-Custom", b"kept"),
        ]);
        let kept = captured_headers(&headers);
        assert_eq!(
            kept,
            [
                ("x-hub-signature-256".to_owned(), "sha256=00".to_owned()),
                ("x-custom".to_owned(), "kept".to_owned())
            ],
            "only the signature and custom header stay"
        );
    }

    #[test]
    fn odd_values_and_surplus_headers_are_dropped() {
        let long = "x".repeat(HEADER_CHARS + 1);
        let mut headers = map(&[("x-binary", &[0xff, 0xfe]), ("x-long", long.as_bytes())]);
        for index in 0..120 {
            headers.append(
                HeaderName::from_bytes(format!("x-h{index}").as_bytes()).unwrap(),
                HeaderValue::from_static("v"),
            );
        }
        let kept = captured_headers(&headers);
        assert_eq!(kept.len(), MAX_HEADERS, "capped");
        assert!(kept.iter().all(|(name, _)| name != "x-binary" && name != "x-long"), "dropped");
    }

    #[test]
    fn event_ids_come_from_a_header_or_a_json_pointer() {
        let headers = map(&[("x-delivery", b" 72d3162e ")]);
        let header = EventIdSource::Header("X-Delivery".to_owned());
        assert_eq!(header.extract(&headers, b""), Some("72d3162e".to_owned()), "trimmed header");
        assert_eq!(header.extract(&HeaderMap::new(), b""), None, "no header");
        let pointer = EventIdSource::Pointer("/id".to_owned());
        assert_eq!(pointer.extract(&headers, br#"{"id":"evt_1"}"#), Some("evt_1".to_owned()));
        assert_eq!(pointer.extract(&headers, br#"{"id":42}"#), Some("42".to_owned()), "number");
        assert_eq!(pointer.extract(&headers, br#"{"id":{}}"#), None, "object");
        assert_eq!(pointer.extract(&headers, b"not json"), None, "not json");
        let long = format!(r#"{{"id":"{}"}}"#, "a".repeat(MAX_PROVIDER_ID_CHARS + 1));
        assert_eq!(pointer.extract(&headers, long.as_bytes()), None, "too long");
    }

    fn stored(body: &[u8], headers: &[(&str, &str)]) -> StoredEvent {
        StoredEvent {
            seq: 1,
            id: EventId::new(),
            received_at: UnixMillis(0),
            origin: "http".to_owned(),
            method: "POST".to_owned(),
            query: None,
            headers: headers.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect(),
            content_type: None,
            body: body.to_vec(),
            provider_event_id: None,
            verified_by: "none".to_owned(),
        }
    }

    #[test]
    fn bodies_are_text_or_base64_and_repeated_headers_join() {
        let text = FeedEvent::from(stored(b"hi", &[("x-a", "1"), ("x-a", "2"), ("x-b", "3")]));
        assert_eq!(text.body, "hi");
        assert_eq!(text.body_encoding, BodyEncoding::Utf8);
        assert_eq!(text.headers["x-a"], "1, 2", "joined");
        let binary = FeedEvent::from(stored(&[0xff, 0x00], &[]));
        assert_eq!(binary.body, "/wA=");
        assert_eq!(binary.body_encoding, BodyEncoding::Base64);
    }
}
