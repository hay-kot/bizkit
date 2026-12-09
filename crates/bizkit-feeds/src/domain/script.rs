//! What a `script` verifier and the `feeds.event_received` hook exchange with
//! scripts, as plain JSON.

use std::collections::BTreeMap;

use http::HeaderMap;
use serde::Deserialize;
use serde_json::{Value, json};

use super::event::usable_provider_id;
use super::{FeedEvent, FeedRow};

/// The input of `feeds.verify`: the feed and the raw request. Headers are
/// the raw set, credentials included, by lowercase name; a repeated name's
/// values are joined with `, `. `body` is the text when the body is UTF-8,
/// else `body_base64` holds it.
pub(crate) fn verify_input(
    feed: &FeedRow,
    query: Option<&str>,
    headers: &HeaderMap,
    body: &[u8],
) -> Value {
    let mut raw: BTreeMap<String, String> = BTreeMap::new();
    for (name, value) in headers {
        let Ok(value) = value.to_str() else { continue };
        raw.entry(name.as_str().to_owned())
            .and_modify(|joined| {
                joined.push_str(", ");
                joined.push_str(value);
            })
            .or_insert_with(|| value.to_owned());
    }
    let (text, base64) = std::str::from_utf8(body)
        .map_or_else(|_| (None, Some(base64_of(body))), |text| (Some(text.to_owned()), None));
    json!({
        "feed": { "id": feed.id, "name": feed.name },
        "request": {
            "method": "POST",
            "query": query.filter(|query| !query.is_empty()),
            "headers": raw,
            "body": text,
            "body_base64": base64,
        },
    })
}

fn base64_of(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The input of `feeds.event_received`.
pub(crate) fn event_input(feed: &FeedRow, event: &FeedEvent) -> Value {
    json!({ "feed": { "id": feed.id, "name": feed.name }, "event": event })
}

/// What a verifier script answers.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Verdict {
    /// True to take the delivery.
    pub accept: bool,
    /// Why it was refused, for the rejection list.
    #[serde(default)]
    pub reason: Option<String>,
    /// The sender's ID for the delivery; overrides the feed's
    /// `event_id_from`.
    #[serde(default)]
    pub event_id: Option<String>,
}

impl Verdict {
    /// The hook point's output check.
    pub(crate) fn check(output: &Value) -> Result<(), String> {
        Self::parse(output).map(drop)
    }

    pub(crate) fn parse(output: &Value) -> Result<Self, String> {
        serde_json::from_value::<Self>(output.clone()).map_err(|err| {
            format!("expected {{ accept: boolean, reason?: string, event_id?: string }}: {err}")
        })
    }

    /// The event ID if the script gave a usable one.
    pub(crate) fn provider_event_id(&self) -> Option<String> {
        self.event_id.clone().and_then(usable_provider_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts_need_a_boolean_and_allow_two_optional_strings() {
        assert!(Verdict::check(&json!({ "accept": true })).is_ok());
        assert!(
            Verdict::check(&json!({ "accept": false, "reason": "no", "event_id": "e" })).is_ok()
        );
        for bad in
            [json!(null), json!({}), json!({ "accept": "yes" }), json!({ "accept": true, "x": 1 })]
        {
            assert!(Verdict::check(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_empty_event_id_counts_as_none() {
        let verdict = Verdict::parse(&json!({ "accept": true, "event_id": "" })).unwrap();
        assert_eq!(verdict.provider_event_id(), None);
    }
}
