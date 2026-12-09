//! Aliases: a second, shorter route to a project operation for callers that
//! know one entity ID but not the workspace and project around it, such as
//! `GET /api/v1/feeds/{feed_id}/events`.

use std::fmt;
use std::sync::Arc;

use super::Method;
use crate::app::Platform;
use crate::error::ApiError;
use crate::ids::{ProjectId, WorkspaceId};
use crate::module::{PublicResolver, PublicTarget};

/// An alias route and how to find the workspace and project behind it.
pub(crate) struct RegisteredAlias {
    pub(crate) op_id: &'static str,
    pub(crate) method: Method,
    /// The path under `/api/v1`, with the entity's param as its only param.
    pub(crate) path: &'static str,
    /// The name of the entity param in `path`.
    pub(crate) param: &'static str,
    pub(crate) resolver: Arc<dyn PublicResolver>,
}

impl fmt::Debug for RegisteredAlias {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegisteredAlias")
            .field("op_id", &self.op_id)
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl RegisteredAlias {
    /// The workspace and project of the entity `key` names. An entity that
    /// doesn't exist is [`ApiError::NotFound`], the same answer the access
    /// check gives a caller who may not see it.
    pub(crate) async fn locate(
        &self,
        platform: &Platform,
        key: &str,
    ) -> Result<(WorkspaceId, ProjectId), ApiError> {
        let PublicTarget { workspace_id, project_id, .. } = self
            .resolver
            .resolve(platform, key)
            .await
            .map_err(ApiError::Internal)?
            .ok_or(ApiError::NotFound)?;
        Ok((workspace_id, project_id))
    }
}
