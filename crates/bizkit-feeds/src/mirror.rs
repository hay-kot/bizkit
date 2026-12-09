//! Mirrors captured records into the feeds that name their source.

use std::sync::Arc;

use async_trait::async_trait;
use bizkit_core::db::ProjectScope;
use bizkit_core::hooks::{TargetCleanup, TargetKind};
use bizkit_core::jobs::{JobCtx, Subscriber};
use bizkit_core::records::RecordCaptured;
use bizkit_core::{Platform, db::WriteTx};
use futures::future::BoxFuture;

use crate::domain::{EventId, FeedId, MirroredRecord, NewEvent, SOURCE_VERIFIER};
use crate::hub::Hub;
use crate::module::FEATURE;
use crate::retention;
use crate::store::{self, Appended};

/// Stores each captured record as an event in every enabled feed of the
/// project that mirrors its source.
///
/// A mirrored event publishes no `feeds.event_received`: the source's own
/// hooks, such as `forms.submission_created`, already cover notifications,
/// and a script on both would post twice.
#[derive(Debug, Clone)]
pub(crate) struct Mirror {
    hub: Arc<Hub>,
}

impl Mirror {
    pub(crate) const fn new(hub: Arc<Hub>) -> Self {
        Self { hub }
    }

    async fn mirror(&self, platform: &Platform, record: &RecordCaptured) -> anyhow::Result<()> {
        let scope = &record.scope;
        if !platform.access().feature_enabled(scope.workspace_id(), FEATURE).await? {
            return Ok(());
        }
        let mirrored = MirroredRecord::new(record)?;
        let mut tx = platform.db().write().await?;
        let targets =
            store::feeds_of_source(&mut *tx, scope, &record.source.kind, &record.source.id).await?;
        let mut stored = Vec::new();
        for target in targets {
            if self.append(&mut tx, platform, target.feed_id, (&mirrored, record)).await? {
                stored.push(target.feed_id);
            }
        }
        tx.commit().await?;
        // After the commit, so a woken reader finds the event.
        for feed_id in stored {
            self.hub.notify(feed_id);
        }
        Ok(())
    }

    /// Stores the record in one feed and prunes it. False when the feed is
    /// disabled or already holds the record.
    async fn append(
        &self,
        tx: &mut WriteTx,
        platform: &Platform,
        feed_id: FeedId,
        (mirrored, record): (&MirroredRecord, &RecordCaptured),
    ) -> anyhow::Result<bool> {
        let scope = &record.scope;
        let Some(feed) =
            store::get_feed(&mut **tx, scope, feed_id).await?.filter(|feed| feed.enabled)
        else {
            return Ok(false);
        };
        let event = NewEvent {
            id: EventId::new(),
            received_at: platform.now(),
            origin: &mirrored.origin,
            method: "POST",
            query: None,
            headers: &mirrored.headers,
            content_type: Some(MirroredRecord::CONTENT_TYPE),
            body: &mirrored.body,
            provider_event_id: Some(&record.record_id),
            verified_by: SOURCE_VERIFIER,
        };
        let Appended::Stored(seq) = store::append_event(tx, scope, feed_id, &event).await? else {
            return Ok(false);
        };
        if let Some(keep) = feed.retention_count {
            store::prune_by_count(tx, scope, feed_id, seq, keep).await?;
        }
        if let Some(cutoff) = retention::expiry_due(&self.hub, &feed, platform.now()) {
            store::prune_by_age(tx, scope, feed_id, cutoff).await?;
        }
        Ok(true)
    }
}

impl Subscriber<RecordCaptured> for Mirror {
    const NAME: &'static str = "feeds.mirror";

    async fn handle(&self, cx: JobCtx, record: RecordCaptured) -> anyhow::Result<()> {
        self.mirror(&cx.platform, &record).await
    }
}

/// Drops the mirror rows of an entity that its owner deleted.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SourceCleanup;

#[async_trait]
impl TargetCleanup for SourceCleanup {
    fn target_deleted<'a>(
        &'a self,
        tx: &'a mut WriteTx,
        scope: &'a ProjectScope,
        kind: &'a TargetKind,
        entity_id: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            store::remove_source_everywhere(tx, scope, kind.id, entity_id).await?;
            Ok(())
        })
    }
}
