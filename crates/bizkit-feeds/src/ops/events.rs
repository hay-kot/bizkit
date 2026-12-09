//! Read a feed's events.

use bizkit_core::ApiError;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, OpCtx, Operation};
use bizkit_core::validate::{FieldErrors, Validate};
use serde::Deserialize;
use utoipa::ToSchema;

use crate::domain::{EVENTS_DEFAULT_LIMIT, EVENTS_MAX_LIMIT, EventPage, FeedEvent, FeedId};
use crate::store;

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
    /// at the oldest event.
    pub after: Option<i64>,
    /// The most events to return, 1 to 500. 100 when left out.
    pub limit: Option<u32>,
}

impl Validate for ListEvents {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if self.after.is_some_and(|after| after < 0) {
            errors.add("after", "must be 0 or more");
        }
        if self.limit.is_some_and(|limit| !(1..=EVENTS_MAX_LIMIT).contains(&limit)) {
            errors.add("limit", format!("must be 1 to {EVENTS_MAX_LIMIT}"));
        }
        errors.into_result()
    }
}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/events`
///
/// Also reachable as `GET /feeds/{feed_id}/events`.
pub(crate) struct EventsList;

impl Operation for EventsList {
    type Input = ListEvents;
    type Output = EventPage;
    const ID: &'static str = "feeds.events.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/events";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "Read a feed's events after a position, oldest first";
    const TAGS: &'static [&'static str] = &["feeds"];

    async fn call(&self, cx: OpCtx, input: ListEvents) -> Result<EventPage, ApiError> {
        let db = cx.platform().db().read();
        let scope = cx.project_scope()?;
        store::get_feed(db, scope, input.feed_id).await?.ok_or(ApiError::NotFound)?;
        let after = input.after.unwrap_or(0);
        let limit = input.limit.unwrap_or(EVENTS_DEFAULT_LIMIT);
        let wanted = usize::try_from(limit).unwrap_or(usize::MAX);
        // One more than asked tells whether another page waits.
        let mut stored =
            store::list_events(db, scope, input.feed_id, after, i64::from(limit) + 1).await?;
        let more = stored.len() > wanted;
        stored.truncate(wanted);
        let next_cursor = stored.last().map_or(after, |event| event.seq);
        let oldest_seq = store::oldest_seq(db, scope, input.feed_id).await?;
        Ok(EventPage {
            items: stored.into_iter().map(FeedEvent::from).collect(),
            next_cursor,
            oldest_seq,
            more,
        })
    }
}
