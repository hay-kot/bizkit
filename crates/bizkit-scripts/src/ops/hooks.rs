//! What scripts can run on: hook points and the items that own them.

use bizkit_core::ApiError;
use bizkit_core::hooks::{HookField, HookKind, HookPoint, OnFailure, TargetKind};
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, OpCtx, Operation};
use bizkit_core::validate::Validate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use crate::reference::{self, ScriptsApi, ScriptsApiEntry};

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
    /// The kind ID, such as `forms.form`. Pass it as `target_kind` to
    /// `scripts.create`.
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

/// One entry of a point's input or output contract.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ScriptsHookField {
    /// A field path such as `form.id`, or for an output the shape to
    /// return.
    pub name: String,
    /// What it holds or means.
    pub doc: String,
}

impl From<&HookField> for ScriptsHookField {
    fn from(field: &HookField) -> Self {
        Self { name: field.name.to_owned(), doc: field.doc.to_owned() }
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
    /// The kind of item that owns scripts on the point.
    pub target: ScriptsTargetKind,
    /// An example of the script's input.
    #[schema(value_type = Object)]
    pub sample: Value,
    /// The fields of the script's first argument.
    pub input: Vec<ScriptsHookField>,
    /// The values the point accepts as a return value. Empty when the
    /// point ignores the return value.
    pub output: Vec<ScriptsHookField>,
    /// The script API on this point: the `ctx` members its caps allow,
    /// the globals and the limits.
    pub reference: ScriptsApi,
}

impl ScriptsHookInfo {
    /// `capabilities` are the `ctx` entries of the registered capabilities
    /// the point gives in the caller's workspace. `None` for a point without
    /// a target kind, which registration refuses.
    fn new(point: &HookPoint, capabilities: &[ScriptsApiEntry]) -> Option<Self> {
        let owner = point.target?;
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
        Some(Self {
            id: point.id.to_owned(),
            summary: point.summary.to_owned(),
            kind,
            budget_ms,
            caps: ScriptsHookCaps { secrets: point.caps.secrets, fetch: point.caps.fetch },
            on_failure,
            target: ScriptsTargetKind::from(owner),
            sample: (point.sample)(),
            input: point.docs.input.iter().map(ScriptsHookField::from).collect(),
            output: point.docs.output.iter().map(ScriptsHookField::from).collect(),
            reference: reference::for_point(point.caps, budget_ms, capabilities),
        })
    }
}

/// The hook points of the server.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ScriptsHookList {
    /// In registration order.
    pub items: Vec<ScriptsHookInfo>,
}

/// The input of `scripts.hooks.list`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListHooks {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// Only the hook points of items of this kind, such as `forms.form`.
    pub target_kind: Option<String>,
}

impl Validate for ListHooks {}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/scripts/hooks`
pub(crate) struct HooksList;

impl Operation for HooksList {
    type Input = ListHooks;
    type Output = ScriptsHookList;
    const ID: &'static str = "scripts.hooks.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/scripts/hooks";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "List the hook points scripts can run on, with their limits and sample input, optionally for one kind of item";
    const TAGS: &'static [&'static str] = &["scripts"];

    async fn call(&self, cx: OpCtx, input: ListHooks) -> Result<ScriptsHookList, ApiError> {
        let platform = cx.platform();
        let mut items = Vec::new();
        for point in platform.hook_points() {
            let capabilities = platform
                .script_capabilities(point, input.workspace_id)
                .await
                .map_err(ApiError::Internal)?;
            let entries = reference::capability_entries(&capabilities);
            let Some(info) = ScriptsHookInfo::new(point, &entries) else { continue };
            if input.target_kind.as_ref().is_none_or(|kind| *kind == info.target.id) {
                items.push(info);
            }
        }
        Ok(ScriptsHookList { items })
    }
}
