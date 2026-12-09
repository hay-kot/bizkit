//! Read a feed's events, and optionally wait for the next one.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use bizkit_core::ApiError;
use bizkit_core::db::ProjectScope;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, OpCtx, Operation};
use bizkit_core::validate::{FieldErrors, Validate};
use http::StatusCode;
use serde::Deserialize;
use sqlx::SqlitePool;
use tokio::sync::watch;
use utoipa::ToSchema;

use crate::domain::{EVENTS_DEFAULT_LIMIT, EVENTS_MAX_LIMIT, EventPage, FeedEvent, FeedId};
use crate::hub::Hub;
use crate::{retention, store};

/// The longest `wait`, in seconds. MCP calls are capped lower by core.
const MAX_WAIT_SECS: u32 = 25;

/// Where `after` comes from when the caller doesn't give it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CursorSource {
    /// The position the caller stored with `feeds.cursor.put`.
    Stored,
}

/// The input of `feeds.events.list`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListEvents {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The feed.
    pub feed_id: FeedId,
    /// Return events with a `seq` above this. 0 when left out, which starts
    /// at the oldest event. A value that skips pruned events answers 410.
    pub after: Option<i64>,
    /// `stored` reads `after` from the cursor the caller stored, instead of
    /// from `after`. The two do not go together. Reading never moves the
    /// stored cursor.
    pub cursor: Option<CursorSource>,
    /// The most events to return, 1 to 500. 100 when left out.
    pub limit: Option<u32>,
    /// Seconds to hold the request when nothing is past `after`, 0 to 25.
    /// 0 when left out. MCP calls wait at most 10.
    pub wait: Option<u32>,
}

impl Validate for ListEvents {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if self.after.is_some_and(|after| after < 0) {
            errors.add("after", "must be 0 or more");
        }
        if self.after.is_some() && self.cursor.is_some() {
            errors.add("cursor", "can't go with after");
        }
        if self.limit.is_some_and(|limit| !(1..=EVENTS_MAX_LIMIT).contains(&limit)) {
            errors.add("limit", format!("must be 1 to {EVENTS_MAX_LIMIT}"));
        }
        if self.wait.is_some_and(|wait| wait > MAX_WAIT_SECS) {
            errors.add("wait", format!("must be 0 to {MAX_WAIT_SECS} seconds"));
        }
        errors.into_result()
    }
}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/events`
///
/// Also reachable as `GET /feeds/{feed_id}/events`.
pub(crate) struct EventsList {
    hub: Arc<Hub>,
}

impl EventsList {
    pub(crate) const fn new(hub: Arc<Hub>) -> Self {
        Self { hub }
    }
}

/// What one read of the feed asks for.
#[derive(Clone, Copy)]
struct Read<'a> {
    scope: &'a ProjectScope,
    feed_id: FeedId,
    after: i64,
    /// Whether `after` is a position the client holds, so events it never
    /// saw may have been pruned. Without it the read starts at the oldest.
    held: bool,
    limit: u32,
}

impl Operation for EventsList {
    type Input = ListEvents;
    type Output = EventPage;
    const ID: &'static str = "feeds.events.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/events";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "Read a feed's events after a position, oldest first; `wait` holds the request until one arrives";
    const TAGS: &'static [&'static str] = &["feeds"];
    const ERRORS: &'static [StatusCode] = &[StatusCode::GONE];

    async fn call(&self, cx: OpCtx, input: ListEvents) -> Result<EventPage, ApiError> {
        let db = cx.platform().db().read();
        let scope = cx.project_scope()?;
        let feed = store::get_feed(db, scope, input.feed_id).await?.ok_or(ApiError::NotFound)?;
        if let Some(cutoff) = retention::expiry_due(&self.hub, &feed, cx.now()) {
            let mut tx = cx.write().await?;
            store::prune_by_age(&mut tx, scope, feed.id, cutoff).await?;
            tx.commit().await?;
        }

        let (after, held, stored) = match input.cursor {
            Some(CursorSource::Stored) => {
                let holder = cx.principal_key().ok_or(ApiError::Unauthenticated)?;
                let stored = store::get_cursor(db, scope, feed.id, &holder).await?;
                (stored.unwrap_or(0), stored.is_some(), Some(stored.unwrap_or(0)))
            }
            None => (input.after.unwrap_or(0), input.after.is_some(), None),
        };
        let read = Read {
            scope,
            feed_id: feed.id,
            after,
            held,
            limit: input.limit.unwrap_or(EVENTS_DEFAULT_LIMIT),
        };
        let wait = Duration::from_secs(u64::from(input.wait.unwrap_or(0)));
        // Subscribed before the first read, so an event that commits between
        // the read and the wait still wakes it.
        let mut wake = (!wait.is_zero()).then(|| self.hub.subscribe(feed.id));
        let mut page = read_page(db, &read).await?;
        if let Some(wake) = wake.as_mut().filter(|_| page.items.is_empty()) {
            // No connection is held here: `read_page` returned its own.
            let shutdown = cx.platform().shutdown_token();
            if wait_for_event(wake, wait, shutdown.cancelled()).await {
                page = read_page(db, &read).await?;
            }
        }
        page.cursor = stored;
        Ok(page)
    }
}

/// Waits for a wake-up, the end of `wait` or `stop`. False when `stop`
/// finished first, so the caller answers with what it has.
async fn wait_for_event(
    wake: &mut watch::Receiver<()>,
    wait: Duration,
    stop: impl Future<Output = ()>,
) -> bool {
    tokio::select! {
        _ = wake.changed() => true,
        () = tokio::time::sleep(wait) => true,
        () = stop => false,
    }
}

async fn read_page(db: &SqlitePool, read: &Read<'_>) -> Result<EventPage, ApiError> {
    let Read { scope, feed_id, after, held, limit } = *read;
    let bounds = store::bounds(db, scope, feed_id).await?.ok_or(ApiError::NotFound)?;
    // An empty feed starts where the next event goes, so a reader who saw
    // up to the last pruned event is current and one who didn't is not.
    let first_kept = bounds.oldest.unwrap_or(bounds.next_seq);
    if held && after < first_kept - 1 {
        return Err(ApiError::Gone {
            message: "events after this position were pruned".to_owned(),
            data: [("oldest_seq".to_owned(), first_kept.into())].into(),
        });
    }
    let wanted = usize::try_from(limit).unwrap_or(usize::MAX);
    // One more than asked tells whether another page waits.
    let mut stored = store::list_events(db, scope, feed_id, after, i64::from(limit) + 1).await?;
    let more = stored.len() > wanted;
    stored.truncate(wanted);
    let next_cursor = stored.last().map_or(after, |event| event.seq);
    Ok(EventPage {
        items: stored.into_iter().map(FeedEvent::from).collect(),
        next_cursor,
        oldest_seq: bounds.oldest,
        more,
        cursor: None,
    })
}
