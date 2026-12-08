//! What a workspace is, as the rest of core sees it.

use serde::Serialize;
use utoipa::ToSchema;

use crate::ids::WorkspaceId;
use crate::ops::Role;
use crate::time::UnixMillis;

/// A workspace.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct Workspace {
    /// The workspace.
    pub id: WorkspaceId,
    /// The URL-safe name, unique across the instance.
    pub slug: String,
    /// The display name.
    pub name: String,
    /// When it was created.
    pub created_at: UnixMillis,
}

/// A workspace with the calling user's role in it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct MyWorkspace {
    /// The workspace.
    #[serde(flatten)]
    pub workspace: Workspace,
    /// The caller's role.
    pub role: Role,
}
