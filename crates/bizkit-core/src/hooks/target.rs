//! Entities scripts can bind to, and whose scripts a call runs.

use std::fmt;

use async_trait::async_trait;
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};

use crate::app::Platform;
use crate::db::{ProjectScope, WorkspaceScope, WriteTx};
use crate::ids::ProjectId;

/// A kind of entity that owns scripts, such as a form. The module that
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

/// One entity that can own scripts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetEntity {
    /// The canonical ID: what [`HookTarget::entity`] carries for it.
    pub id: String,
    /// Its project.
    pub project_id: ProjectId,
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
}

/// Whose scripts a hook call runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookTarget {
    /// The project.
    pub scope: ProjectScope,
    /// The entity the call is for, as its kind's resolver spells the ID.
    pub entity: String,
}

/// Removes a module's own rows about an entity that another module owns.
/// Modules register one with `ModuleContext::on_target_deleted`.
///
/// Core calls every cleanup from `Platform::hook_target_deleted`, inside the
/// transaction that deletes the entity, so the rows go with it and the
/// owner never has to know which modules point at its entities.
pub trait TargetCleanup: Send + Sync + fmt::Debug + 'static {
    /// Deletes the rows that point at `entity_id`. `kind` is the deleted
    /// entity's kind, and any module may own it: ignore the ones you don't
    /// track.
    fn target_deleted<'a>(
        &'a self,
        tx: &'a mut WriteTx,
        scope: &'a ProjectScope,
        kind: &'a TargetKind,
        entity_id: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<()>>;
}
