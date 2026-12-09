//! What scripts can attach to: feeds as a target kind, the `feeds.verify`
//! point that a `script` verifier runs, and `feeds.event_received`.

use std::time::Duration;

use async_trait::async_trait;
use bizkit_core::Platform;
use bizkit_core::db::WorkspaceScope;
use bizkit_core::hooks::{
    Caps, HookDocs, HookField, HookKind, HookPoint, HookSource, HookTarget, OnFailure,
    TargetEntity, TargetKind, TargetResolver,
};
use bizkit_core::jobs::Event;
use serde_json::{Value, json};

use crate::domain::{FeedEvent, FeedId, Verdict, event_input};
use crate::events::EventReceived;
use crate::store;

/// Scripts on the feeds points can bind to one feed.
pub(crate) static FEED: TargetKind = TargetKind { id: "feeds.feed", noun: "feed", plural: "feeds" };

fn feed_sample() -> Value {
    json!({ "id": "0190a5d0-0000-7000-8000-000000000001", "name": "GitHub" })
}

fn verify_sample() -> Value {
    json!({
        "feed": feed_sample(),
        "request": {
            "method": "POST",
            "query": null,
            "headers": { "content-type": "application/json", "x-signature": "abc123" },
            "body": "{\"ok\":true}",
            "body_base64": null,
        },
    })
}

fn event_sample() -> Value {
    json!({
        "feed": feed_sample(),
        "event": {
            "seq": 1,
            "id": "0190a5d0-0000-7000-8000-000000000002",
            "received_at": 1_796_688_000_000_u64,
            "origin": "http",
            "method": "POST",
            "query": null,
            "headers": { "content-type": "application/json" },
            "content_type": "application/json",
            "body": "{\"ok\":true}",
            "body_encoding": "utf8",
            "provider_event_id": null,
            "verified_by": "script",
        },
    })
}

/// Decides a delivery for a feed whose verifier is `script`. The input has
/// the raw headers. It fails closed: a failed run answers 503 so the sender
/// retries.
pub(crate) const VERIFY: HookPoint = HookPoint {
    id: "feeds.verify",
    summary: "Decide whether a delivery is genuine, for senders with no ready-made verifier. Return { accept, reason?, event_id? }.",
    sample: verify_sample,
    kind: HookKind::Sync { budget: Duration::from_millis(50), output: Verdict::check },
    target: Some(&FEED),
    caps: Caps { secrets: true, fetch: false },
    on_failure: OnFailure::Closed,
    redact_input: &["/request/headers"],
    docs: HookDocs {
        input: &[
            HookField::new("feed.id", "The feed's ID."),
            HookField::new("feed.name", "The feed's name."),
            HookField::new("request.method", "The HTTP method of the delivery."),
            HookField::new("request.query", "The raw query string, or null."),
            HookField::new(
                "request.headers",
                "All raw headers by lower-case name. Their values are not stored with the run.",
            ),
            HookField::new("request.body", "The body as text, or null when it is not UTF-8."),
            HookField::new(
                "request.body_base64",
                "The body in base64 when it is not text, else null.",
            ),
        ],
        output: &[
            HookField::new("{ accept: true }", "Store the delivery."),
            HookField::new(
                "{ accept: true, event_id }",
                "Store it with the sender's event ID. It overrides the feed's event_id_from.",
            ),
            HookField::new(
                "{ accept: false, reason }",
                "Refuse it with a rejection row. The reason is optional.",
            ),
        ],
    },
};

/// Runs as a job after each stored event.
pub(crate) const EVENT_RECEIVED: HookPoint = HookPoint {
    id: "feeds.event_received",
    summary: "After a feed stores an event, such as to forward it to a chat channel.",
    sample: event_sample,
    kind: HookKind::Async { event: EventReceived::NAME },
    target: Some(&FEED),
    caps: Caps { secrets: true, fetch: true },
    on_failure: OnFailure::Open,
    redact_input: &[],
    docs: HookDocs {
        input: &[
            HookField::new("feed.id", "The feed's ID."),
            HookField::new("feed.name", "The feed's name."),
            HookField::new("event.seq", "The event's position in the feed."),
            HookField::new("event.id", "The event's ID."),
            HookField::new("event.received_at", "When it arrived, in Unix milliseconds."),
            HookField::new(
                "event.origin",
                "http for a delivery, or the source of a mirrored record, such as forms.form:<id>.",
            ),
            HookField::new("event.method", "The HTTP method. A mirrored record says POST."),
            HookField::new("event.query", "The raw query string, or null."),
            HookField::new(
                "event.headers",
                "The stored headers by lower-case name. Credentials are not kept.",
            ),
            HookField::new("event.content_type", "The content type, or null."),
            HookField::new(
                "event.body",
                "The raw body, as text or as base64 when body_encoding says so.",
            ),
            HookField::new("event.body_encoding", "utf8 or base64."),
            HookField::new("event.provider_event_id", "The sender's event ID, or null."),
            HookField::new(
                "event.verified_by",
                "What vouched for it: none, hmac_body:<SECRET_NAME>, or source for a mirrored record.",
            ),
        ],
        output: &[],
    },
};

/// Finds feeds for the target picker and for binding checks.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FeedResolver;

#[async_trait]
impl TargetResolver for FeedResolver {
    async fn find(
        &self,
        platform: &Platform,
        scope: &WorkspaceScope,
        ids: &[String],
    ) -> anyhow::Result<Vec<TargetEntity>> {
        let mut found = Vec::new();
        for id in ids.iter().filter_map(|id| id.parse::<FeedId>().ok()) {
            if let Some((project_id, _)) =
                store::find_in_workspace(platform.db().read(), scope, id).await?
            {
                found.push(TargetEntity { id: id.to_string(), project_id });
            }
        }
        Ok(found)
    }
}

/// Turns an [`EventReceived`] into the scripts' target and input.
#[derive(Debug, Clone, Copy)]
pub(crate) struct EventSource;

impl HookSource<EventReceived> for EventSource {
    fn target(&self, event: &EventReceived) -> Option<HookTarget> {
        Some(HookTarget { scope: event.scope, entity: event.feed_id.to_string() })
    }

    async fn input(
        &self,
        platform: &Platform,
        event: &EventReceived,
    ) -> anyhow::Result<Option<Value>> {
        let db = platform.db().read();
        let Some(feed) = store::get_feed(db, &event.scope, event.feed_id).await? else {
            return Ok(None);
        };
        let stored = store::list_events(db, &event.scope, event.feed_id, event.seq - 1, 1).await?;
        // Retention may have pruned the event before the job ran.
        let Some(stored) = stored.into_iter().find(|stored| stored.seq == event.seq) else {
            return Ok(None);
        };
        Ok(Some(event_input(&feed, &FeedEvent::from(stored))))
    }
}
