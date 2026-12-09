//! The feeds operations, under
//! `/workspaces/{workspace_id}/projects/{project_id}/feeds`.

mod cursor;
mod events;
mod feeds;
mod rejections;
mod sources;
mod test_verify;

use std::sync::Arc;

use bizkit_core::ModuleContext;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::Operation as _;
use bizkit_core::validate::Validate;
use serde::Deserialize;
use utoipa::ToSchema;

use crate::hub::Hub;
use crate::resolve::FeedById;

/// The input of the operations that name only the project.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FeedsInProject {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
}

impl Validate for FeedsInProject {}

pub(crate) fn register(cx: &mut ModuleContext<'_>, hub: &Arc<Hub>) -> anyhow::Result<()> {
    cx.op(feeds::FeedsList)?;
    cx.op(feeds::FeedsGet)?;
    cx.op(feeds::FeedsCreate)?;
    cx.op(feeds::FeedsUpdate)?;
    cx.op(feeds::FeedsDelete)?;
    cx.op(feeds::FeedsRotateKey)?;
    cx.op(test_verify::FeedsTestVerify)?;
    cx.op(rejections::RejectionsList)?;
    cx.op(events::EventsList::new(Arc::clone(hub)))?;
    cx.op(cursor::CursorPut)?;
    cx.op(sources::SourcesList)?;
    cx.op(sources::SourcesPut)?;
    cx.op(sources::SourcesDelete)?;
    cx.op(sources::SourcesFind)?;
    cx.op_alias(events::EventsList::ID, "/feeds/{feed_id}/events", FeedById)
}
