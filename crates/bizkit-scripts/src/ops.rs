//! The scripts operations, under
//! `/workspaces/{workspace_id}/projects/{project_id}/scripts`.

mod check;
mod hooks;
mod runs;
mod scripts;

use bizkit_core::ModuleContext;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::validate::Validate;
use serde::Deserialize;
use utoipa::ToSchema;

use crate::runner::ScriptsRunner;

/// The input of the operations that name only the project.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScriptsInProject {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
}

impl Validate for ScriptsInProject {}

pub(crate) fn register(cx: &mut ModuleContext<'_>, runner: &ScriptsRunner) -> anyhow::Result<()> {
    cx.op(hooks::HooksList)?;
    cx.op(hooks::TargetsList)?;
    cx.op(scripts::ScriptsList)?;
    cx.op(scripts::ScriptsGet)?;
    cx.op(scripts::ScriptsCreate(runner.clone()))?;
    cx.op(scripts::ScriptsUpdate(runner.clone()))?;
    cx.op(scripts::ScriptsDelete)?;
    cx.op(runs::RunsList)?;
    cx.op(runs::RunsGet)
}
