//! What scripts can attach to: hook points and their target entities.

use bizkit_core::ApiError;
use bizkit_core::hooks::{HookKind, HookPoint, OnFailure, TargetKind};
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, OpCtx, Operation};
use bizkit_core::validate::Validate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use super::ScriptsInProject;
use super::check::field_error;

/// When a hook point runs.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HookKindName {
    /// Inside a request, which waits for the script.
    Sync,
    /// As a background job for each event.
    Async,
}

/// What a failed sync run means for the request.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OnFailureName {
    /// The request goes on as if no script ran.
    Open,
    /// The request is refused.
    Closed,
}

/// What a script on a hook point may use besides `ctx.log`.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub(crate) struct ScriptsHookCaps {
    /// `ctx.secrets`: the project's secrets by name.
    pub secrets: bool,
    /// `ctx.fetch`: outbound HTTP to public addresses.
    pub fetch: bool,
}

/// The kind of entity a hook point's scripts bind to.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ScriptsTargetKind {
    /// The kind ID, such as `forms.form`. Pass it to `scripts.targets.list`.
    pub id: String,
    /// What to call one in the UI, such as `form`.
    pub noun: String,
    /// The plural, such as `forms`.
    pub plural: String,
}

impl From<&TargetKind> for ScriptsTargetKind {
    fn from(kind: &TargetKind) -> Self {
        Self { id: kind.id.to_owned(), noun: kind.noun.to_owned(), plural: kind.plural.to_owned() }
    }
}

/// A place a script can run.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ScriptsHookInfo {
    /// The hook point ID, such as `forms.submission_created`.
    pub id: String,
    /// What the point is for, in one line.
    pub summary: String,
    /// Whether the point runs in the request or as a background job.
    pub kind: HookKindName,
    /// The time budget of a sync script, in milliseconds. Absent on async
    /// points.
    pub budget_ms: Option<u64>,
    /// What scripts on the point may use.
    pub caps: ScriptsHookCaps,
    /// What a failed run means. Absent on async points, which retry.
    pub on_failure: Option<OnFailureName>,
    /// The entity kind scripts bind to. Absent when scripts on the point
    /// are project-wide, which only `*` as the target means.
    pub target: Option<ScriptsTargetKind>,
    /// An example of the script's input.
    #[schema(value_type = Object)]
    pub sample: Value,
}

impl From<&HookPoint> for ScriptsHookInfo {
    fn from(point: &HookPoint) -> Self {
        let (kind, budget_ms) = match point.kind {
            HookKind::Sync { budget, .. } => {
                (HookKindName::Sync, Some(u64::try_from(budget.as_millis()).unwrap_or(u64::MAX)))
            }
            HookKind::Async { .. } => (HookKindName::Async, None),
        };
        let on_failure = point.is_sync().then_some(match point.on_failure {
            OnFailure::Open => OnFailureName::Open,
            OnFailure::Closed => OnFailureName::Closed,
        });
        Self {
            id: point.id.to_owned(),
            summary: point.summary.to_owned(),
            kind,
            budget_ms,
            caps: ScriptsHookCaps { secrets: point.caps.secrets, fetch: point.caps.fetch },
            on_failure,
            target: point.target.map(ScriptsTargetKind::from),
            sample: (point.sample)(),
        }
    }
}

/// The hook points of the server.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ScriptsHookList {
    /// In registration order.
    pub items: Vec<ScriptsHookInfo>,
}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/scripts/hooks`
pub(crate) struct HooksList;

impl Operation for HooksList {
    type Input = ScriptsInProject;
    type Output = ScriptsHookList;
    const ID: &'static str = "scripts.hooks.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/scripts/hooks";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str =
        "List the hook points scripts can run on, with their limits and sample input";
    const TAGS: &'static [&'static str] = &["scripts"];

    fn call(
        &self,
        cx: OpCtx,
        _input: ScriptsInProject,
    ) -> impl Future<Output = Result<ScriptsHookList, ApiError>> + Send {
        let items = cx.platform().hook_points().iter().map(ScriptsHookInfo::from).collect();
        std::future::ready(Ok(ScriptsHookList { items }))
    }
}

/// The input of `scripts.targets.list`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScriptsTargetsQuery {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The target kind ID, from the `target` of a hook point, such as
    /// `forms.form`.
    pub kind: String,
}

impl Validate for ScriptsTargetsQuery {}

/// One entity a script can bind to.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ScriptsTargetOption {
    /// The ID to put in a script's `targets`.
    pub id: String,
    /// A display name, such as the form's name.
    pub label: String,
}

/// The entities of one target kind in the project.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ScriptsTargetList {
    /// By name.
    pub items: Vec<ScriptsTargetOption>,
}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/scripts/targets`
pub(crate) struct TargetsList;

impl Operation for TargetsList {
    type Input = ScriptsTargetsQuery;
    type Output = ScriptsTargetList;
    const ID: &'static str = "scripts.targets.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/scripts/targets";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str =
        "List the entities of a target kind in the project, for a target picker";
    const TAGS: &'static [&'static str] = &["scripts"];

    async fn call(
        &self,
        cx: OpCtx,
        input: ScriptsTargetsQuery,
    ) -> Result<ScriptsTargetList, ApiError> {
        let platform = cx.platform();
        let (_, resolver) = platform
            .hook_target_kind(&input.kind)
            .ok_or_else(|| field_error("kind", format!("unknown target kind {}", input.kind)))?;
        let items = resolver
            .list(platform, cx.project_scope()?)
            .await?
            .into_iter()
            .map(|entity| ScriptsTargetOption { id: entity.id, label: entity.label })
            .collect();
        Ok(ScriptsTargetList { items })
    }
}
