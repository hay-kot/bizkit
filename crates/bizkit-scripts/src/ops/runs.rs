//! The recorded runs of a script.

use bizkit_core::ApiError;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, OpCtx, Operation};
use bizkit_core::validate::{FieldErrors, Validate};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::domain::{KEEP_RUNS, RunId, ScriptId, ScriptRun, ScriptRunSummary};
use crate::store;

const DEFAULT_LIMIT: i64 = 50;

/// The runs of one script.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ScriptRunList {
    /// Newest first.
    pub items: Vec<ScriptRunSummary>,
}

/// The input of `scripts.runs.list`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListRuns {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The script.
    pub script_id: ScriptId,
    /// How many runs to return, 1 to 100. 50 when left out.
    pub limit: Option<u32>,
}

impl Validate for ListRuns {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if self.limit.is_some_and(|limit| limit == 0 || i64::from(limit) > KEEP_RUNS) {
            errors.add("limit", format!("must be 1 to {KEEP_RUNS}"));
        }
        errors.into_result()
    }
}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/scripts/{script_id}/runs`
pub(crate) struct RunsList;

impl Operation for RunsList {
    type Input = ListRuns;
    type Output = ScriptRunList;
    const ID: &'static str = "scripts.runs.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/scripts/{script_id}/runs";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "List a script's recorded runs, newest first";
    const TAGS: &'static [&'static str] = &["scripts"];

    async fn call(&self, cx: OpCtx, input: ListRuns) -> Result<ScriptRunList, ApiError> {
        let scope = cx.project_scope()?;
        let db = cx.platform().db();
        if store::get_script(db, scope, input.script_id).await?.is_none() {
            return Err(ApiError::NotFound);
        }
        let limit = input.limit.map_or(DEFAULT_LIMIT, i64::from);
        let items = store::list_runs(db, scope, input.script_id, limit).await?;
        Ok(ScriptRunList { items })
    }
}

/// The input of `scripts.runs.get`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[expect(clippy::struct_field_names, reason = "the fields are path params")]
pub(crate) struct GetRun {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The script.
    pub script_id: ScriptId,
    /// The run.
    pub run_id: RunId,
}

impl Validate for GetRun {}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/scripts/{script_id}/runs/{run_id}`
pub(crate) struct RunsGet;

impl Operation for RunsGet {
    type Input = GetRun;
    type Output = ScriptRun;
    const ID: &'static str = "scripts.runs.get";
    const METHOD: Method = Method::Get;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/scripts/{script_id}/runs/{run_id}";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "Get one recorded run with its logs, output and error";
    const TAGS: &'static [&'static str] = &["scripts"];

    async fn call(&self, cx: OpCtx, input: GetRun) -> Result<ScriptRun, ApiError> {
        store::get_run(cx.platform().db(), cx.project_scope()?, input.script_id, input.run_id)
            .await?
            .ok_or(ApiError::NotFound)
    }
}
