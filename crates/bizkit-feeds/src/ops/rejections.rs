//! Read the deliveries a feed refused.

use bizkit_core::ApiError;
use bizkit_core::ops::{Access, Level, Method, OpCtx, Operation};

use super::feeds::FeedPath;
use crate::domain::RejectionList;
use crate::store;

/// `GET /workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/rejections`
pub(crate) struct RejectionsList;

impl Operation for RejectionsList {
    type Input = FeedPath;
    type Output = RejectionList;
    const ID: &'static str = "feeds.rejections.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/rejections";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str =
        "List why a feed refused deliveries, newest first (headers and reason, never the body)";
    const TAGS: &'static [&'static str] = &["feeds"];

    async fn call(&self, cx: OpCtx, input: FeedPath) -> Result<RejectionList, ApiError> {
        let db = cx.platform().db().read();
        let scope = cx.project_scope()?;
        store::get_feed(db, scope, input.feed_id).await?.ok_or(ApiError::NotFound)?;
        Ok(RejectionList { items: store::list_rejections(db, scope, input.feed_id).await? })
    }
}
