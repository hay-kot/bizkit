//! What scripts can attach to: feeds as a target kind, the `feeds.verify`
//! point that a `script` verifier runs, and `feeds.event_received`.

use std::time::Duration;

use async_trait::async_trait;
use bizkit_core::Platform;
use bizkit_core::db::{ProjectScope, WorkspaceScope};
use bizkit_core::hooks::{
    Caps, HookKind, HookPoint, HookSource, HookTarget, OnFailure, TargetEntity, TargetKind,
    TargetResolver,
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
            if let Some((project_id, name)) =
                store::find_in_workspace(platform.db().read(), scope, id).await?
            {
                found.push(TargetEntity { id: id.to_string(), project_id, label: name });
            }
        }
        Ok(found)
    }

    async fn list(
        &self,
        platform: &Platform,
        scope: &ProjectScope,
    ) -> anyhow::Result<Vec<TargetEntity>> {
        let feeds = store::list_feeds(platform.db().read(), scope).await?;
        Ok(feeds
            .into_iter()
            .map(|feed| TargetEntity {
                id: feed.id.to_string(),
                project_id: scope.project_id(),
                label: feed.name,
            })
            .collect())
    }
}

/// Turns an [`EventReceived`] into the scripts' target and input.
#[derive(Debug, Clone, Copy)]
pub(crate) struct EventSource;

impl HookSource<EventReceived> for EventSource {
    fn target(&self, event: &EventReceived) -> Option<HookTarget> {
        Some(HookTarget { scope: event.scope, entity: Some(event.feed_id.to_string()) })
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
