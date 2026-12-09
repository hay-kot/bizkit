//! Entities scripts can bind to, and whose scripts a call runs.

use std::fmt;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::HookPoint;
use crate::app::Platform;
use crate::db::{ProjectScope, WorkspaceScope};
use crate::ids::ProjectId;

/// A kind of entity scripts can bind to, such as a form. The module that
/// owns the entities declares it with `ModuleContext::hook_target_kind`.
#[derive(Debug)]
pub struct TargetKind {
    /// Owned like a point ID: `<module>.<name>`, such as `forms.form`.
    pub id: &'static str,
    /// The UI noun, such as `form`.
    pub noun: &'static str,
    /// Its plural, such as `forms`.
    pub plural: &'static str,
}

/// One entity a script can bind to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetEntity {
    /// The canonical ID: what [`HookTarget::entity`] carries for it.
    pub id: String,
    /// Its project.
    pub project_id: ProjectId,
    /// A display name, such as the form's name.
    pub label: String,
}

/// Looks up entities of one [`TargetKind`].
#[async_trait]
pub trait TargetResolver: Send + Sync + fmt::Debug + 'static {
    /// The entities among `ids` that exist in the workspace, with canonical
    /// IDs. IDs that don't parse or don't exist are left out.
    async fn find(
        &self,
        platform: &Platform,
        scope: &WorkspaceScope,
        ids: &[String],
    ) -> anyhow::Result<Vec<TargetEntity>>;

    /// Every entity of the kind in one project, by label, for a target
    /// picker.
    async fn list(
        &self,
        platform: &Platform,
        scope: &ProjectScope,
    ) -> anyhow::Result<Vec<TargetEntity>>;
}

/// Whose scripts a hook call runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookTarget {
    /// The project.
    pub scope: ProjectScope,
    /// The entity the call is for, as its kind's resolver spells the ID.
    /// Expected when the point has a target kind; without it only
    /// project-wide scripts run.
    pub entity: Option<String>,
}

impl HookTarget {
    /// Warns when a point with a target kind gets no entity, which would
    /// silently skip every bound script.
    pub(crate) fn check_entity(&self, point: &HookPoint) {
        if let Some(kind) = point.target
            && self.entity.is_none()
        {
            tracing::warn!(point = point.id, kind = kind.id, "hook call without an entity");
        }
    }
}
