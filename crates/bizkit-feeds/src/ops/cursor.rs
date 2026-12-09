//! The caller's stored position in a feed.

use bizkit_core::ApiError;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, OpCtx, Operation};
use bizkit_core::validate::{FieldErrors, Validate};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::domain::FeedId;
use crate::store;

/// The input of `feeds.cursor.put`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PutCursor {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The feed.
    pub feed_id: FeedId,
    /// The last `seq` the caller handled; `feeds.events.list` with
    /// `cursor=stored` reads after it.
    pub seq: i64,
}

impl Validate for PutCursor {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if self.seq < 0 {
            errors.add("seq", "must be 0 or more");
        }
        errors.into_result()
    }
}

/// The cursor as stored.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct Cursor {
    /// The stored position.
    pub seq: i64,
}

/// `PUT /workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/cursor`
///
/// Read access is enough: a cursor belongs to the token or user that stores
/// it and changes nothing for anyone else.
pub(crate) struct CursorPut;

impl Operation for CursorPut {
    type Input = PutCursor;
    type Output = Cursor;
    const ID: &'static str = "feeds.cursor.put";
    const METHOD: Method = Method::Put;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/cursor";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str =
        "Store the caller's position in a feed, for `cursor=stored` reads";
    const TAGS: &'static [&'static str] = &["feeds"];

    async fn call(&self, cx: OpCtx, input: PutCursor) -> Result<Cursor, ApiError> {
        let scope = cx.project_scope()?;
        let holder = cx.principal_key().ok_or(ApiError::Unauthenticated)?;
        let mut tx = cx.write().await?;
        store::get_feed(&mut *tx, scope, input.feed_id).await?.ok_or(ApiError::NotFound)?;
        store::put_cursor(&mut tx, scope, input.feed_id, &holder, (input.seq, cx.now())).await?;
        tx.commit().await?;
        Ok(Cursor { seq: input.seq })
    }
}
