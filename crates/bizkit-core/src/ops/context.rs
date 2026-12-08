//! What an operation knows about its call.

use super::Principal;
use crate::app::Platform;
use crate::db::{ProjectScope, WorkspaceScope, WriteTx};
use crate::error::ApiError;
use crate::time::UnixMillis;

/// The call an operation runs in. The registry builds it after the access
/// check, so the scopes it holds are proof of that check.
#[derive(Debug, Clone)]
pub struct OpCtx {
    platform: Platform,
    principal: Option<Principal>,
    workspace: Option<WorkspaceScope>,
    project: Option<ProjectScope>,
    request_id: String,
}

impl OpCtx {
    pub(crate) const fn new(
        platform: Platform,
        principal: Option<Principal>,
        workspace: Option<WorkspaceScope>,
        project: Option<ProjectScope>,
        request_id: String,
    ) -> Self {
        Self { platform, principal, workspace, project, request_id }
    }

    /// The platform: config, database, clock and registry.
    #[must_use]
    pub const fn platform(&self) -> &Platform {
        &self.platform
    }

    /// The caller, if signed in.
    #[must_use]
    pub const fn principal(&self) -> Option<&Principal> {
        self.principal.as_ref()
    }

    /// `user:<id>` or `token:<id>` for the caller, for state kept per caller.
    #[must_use]
    pub fn principal_key(&self) -> Option<String> {
        self.principal.as_ref().map(Principal::key)
    }

    /// The scope of a workspace or project operation.
    ///
    /// # Errors
    ///
    /// `Internal` when the operation has neither access kind.
    pub fn workspace_scope(&self) -> Result<&WorkspaceScope, ApiError> {
        self.workspace.as_ref().ok_or_else(|| {
            ApiError::Internal(anyhow::anyhow!("workspace scope outside a workspace operation"))
        })
    }

    /// The scope of a project operation.
    ///
    /// # Errors
    ///
    /// `Internal` when the operation isn't a project operation.
    pub fn project_scope(&self) -> Result<&ProjectScope, ApiError> {
        self.project.as_ref().ok_or_else(|| {
            ApiError::Internal(anyhow::anyhow!("project scope outside a project operation"))
        })
    }

    /// The request id, for logs and queued work.
    #[must_use]
    pub fn request_id(&self) -> &str {
        &self.request_id
    }

    /// The current time from the platform clock.
    #[must_use]
    pub fn now(&self) -> UnixMillis {
        self.platform.now()
    }

    /// Starts a write transaction tagged with this request's id.
    ///
    /// # Errors
    ///
    /// `Internal` when no write transaction can start.
    pub async fn write(&self) -> Result<WriteTx, ApiError> {
        Ok(self.platform.db().write().await?.with_request_id(&self.request_id))
    }
}
