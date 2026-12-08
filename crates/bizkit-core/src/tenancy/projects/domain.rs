//! What a project is.

use serde::Serialize;
use utoipa::ToSchema;

use crate::ids::ProjectId;
use crate::time::UnixMillis;

/// A project.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct Project {
    /// The project.
    pub id: ProjectId,
    /// The URL-safe name, unique in the workspace.
    pub slug: String,
    /// The display name.
    pub name: String,
    /// When it was created.
    pub created_at: UnixMillis,
}
