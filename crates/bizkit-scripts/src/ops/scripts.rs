//! Create, read, change and delete scripts.

use bizkit_core::ApiError;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, NoContent, OpCtx, Operation, Success};
use bizkit_core::validate::{FieldErrors, Validate, check_name};
use http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::check::{check_loads, known_point, resolve_targets};
use crate::domain::{ANY_ENTITY, Script, ScriptId, ScriptSummary, check_source};
use crate::runner::ScriptsRunner;
use crate::store::{self, NewScript, SaveError, ScriptPatch};

fn save_error(err: SaveError) -> ApiError {
    match err {
        SaveError::SyncConflict(message) => ApiError::Conflict(message),
        SaveError::Db(err) => ApiError::Internal(err.into()),
    }
}

/// The scripts of a project.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ScriptList {
    /// By name, without their sources.
    pub items: Vec<ScriptSummary>,
}

/// The input of `scripts.list`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListScripts {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// Only the scripts on this hook point.
    pub hook: Option<String>,
}

impl Validate for ListScripts {}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/scripts`
pub(crate) struct ScriptsList;

impl Operation for ScriptsList {
    type Input = ListScripts;
    type Output = ScriptList;
    const ID: &'static str = "scripts.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/scripts";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "List the project's scripts, optionally for one hook point";
    const TAGS: &'static [&'static str] = &["scripts"];

    async fn call(&self, cx: OpCtx, input: ListScripts) -> Result<ScriptList, ApiError> {
        let items =
            store::list_scripts(cx.platform().db(), cx.project_scope()?, input.hook.as_deref())
                .await?;
        Ok(ScriptList { items })
    }
}

/// The input of the operations that name one script.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[expect(clippy::struct_field_names, reason = "the fields are path params")]
pub(crate) struct ScriptPath {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The script.
    pub script_id: ScriptId,
}

impl Validate for ScriptPath {}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/scripts/{script_id}`
pub(crate) struct ScriptsGet;

impl Operation for ScriptsGet {
    type Input = ScriptPath;
    type Output = Script;
    const ID: &'static str = "scripts.get";
    const METHOD: Method = Method::Get;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/scripts/{script_id}";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "Get a script with its source and targets";
    const TAGS: &'static [&'static str] = &["scripts"];

    async fn call(&self, cx: OpCtx, input: ScriptPath) -> Result<Script, ApiError> {
        store::get_script(cx.platform().db(), cx.project_scope()?, input.script_id)
            .await?
            .ok_or(ApiError::NotFound)
    }
}

/// The input of `scripts.create`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateScript {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The hook point to run on, from `scripts.hooks.list`. It can't change
    /// later.
    pub hook: String,
    /// A display name, 1 to 120 characters.
    pub name: String,
    /// The JavaScript module, at most 64 KiB, with a default export that
    /// takes the input and `ctx`.
    pub source: String,
    /// Whether the script runs. On when left out.
    pub enabled: Option<bool>,
    /// The entities to run for: IDs of the hook point's target kind, or
    /// `["*"]` for every entity. `["*"]` when left out. A hook point without
    /// a target kind only accepts `*`. A sync hook point runs one script per
    /// entity, so a second one on the same entity is a conflict.
    pub targets: Option<Vec<String>>,
}

impl Validate for CreateScript {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        check_name(&mut errors, "name", &self.name);
        check_source(&mut errors, &self.source);
        errors.into_result()
    }
}

/// `POST /workspaces/{workspace_id}/projects/{project_id}/scripts`
pub(crate) struct ScriptsCreate(pub(super) ScriptsRunner);

impl Operation for ScriptsCreate {
    type Input = CreateScript;
    type Output = Script;
    const ID: &'static str = "scripts.create";
    const METHOD: Method = Method::Post;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/scripts";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Create a script on a hook point";
    const SUCCESS: Success = Success::Created;
    const TAGS: &'static [&'static str] = &["scripts"];
    const ERRORS: &'static [StatusCode] = &[StatusCode::CONFLICT];

    async fn call(&self, cx: OpCtx, input: CreateScript) -> Result<Script, ApiError> {
        let platform = cx.platform();
        let scope = cx.project_scope()?;
        let point = known_point(platform, &input.hook)?;
        let wanted = input.targets.unwrap_or_else(|| vec![ANY_ENTITY.to_owned()]);
        let targets = resolve_targets(platform, scope, point, &wanted).await?;
        check_loads(&self.0, platform, &input.source).await?;
        let new = NewScript {
            hook: point.id,
            sync: point.is_sync(),
            name: input.name.trim(),
            source: &input.source,
            enabled: input.enabled.unwrap_or(true),
            targets: &targets,
        };
        let mut tx = cx.write().await?;
        let id = store::create_script(&mut tx, scope, &new, cx.now()).await.map_err(save_error)?;
        tx.commit().await?;
        store::get_script(platform.db(), scope, id).await?.ok_or(ApiError::NotFound)
    }
}

/// The input of `scripts.update`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UpdateScript {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The script.
    pub script_id: ScriptId,
    /// A new display name, 1 to 120 characters.
    pub name: Option<String>,
    /// A new source, checked like on create.
    pub source: Option<String>,
    /// Turns the script on or off.
    pub enabled: Option<bool>,
    /// New targets, replacing the old ones; see `scripts.create`.
    pub targets: Option<Vec<String>>,
}

impl Validate for UpdateScript {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if let Some(name) = &self.name {
            check_name(&mut errors, "name", name);
        }
        if let Some(source) = &self.source {
            check_source(&mut errors, source);
        }
        errors.into_result()
    }
}

/// `PATCH /workspaces/{workspace_id}/projects/{project_id}/scripts/{script_id}`
pub(crate) struct ScriptsUpdate(pub(super) ScriptsRunner);

impl Operation for ScriptsUpdate {
    type Input = UpdateScript;
    type Output = Script;
    const ID: &'static str = "scripts.update";
    const METHOD: Method = Method::Patch;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/scripts/{script_id}";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str =
        "Change a script's name, source, targets or whether it runs; its hook point is fixed";
    const TAGS: &'static [&'static str] = &["scripts"];
    const ERRORS: &'static [StatusCode] = &[StatusCode::CONFLICT];

    async fn call(&self, cx: OpCtx, input: UpdateScript) -> Result<Script, ApiError> {
        let platform = cx.platform();
        let scope = cx.project_scope()?;
        let current = store::get_script(platform.db(), scope, input.script_id)
            .await?
            .ok_or(ApiError::NotFound)?;
        let point = known_point(platform, &current.hook)?;
        let targets = match &input.targets {
            Some(wanted) => Some(resolve_targets(platform, scope, point, wanted).await?),
            None => None,
        };
        if let Some(source) = &input.source {
            check_loads(&self.0, platform, source).await?;
        }
        let patch = ScriptPatch {
            name: input.name.as_deref().map(str::trim),
            source: input.source.as_deref(),
            enabled: input.enabled,
            targets: targets.as_deref(),
        };
        let mut tx = cx.write().await?;
        let found = store::update_script(
            &mut tx,
            scope,
            input.script_id,
            (point.id, point.is_sync()),
            (&patch, cx.now()),
        )
        .await
        .map_err(save_error)?;
        if !found {
            return Err(ApiError::NotFound);
        }
        tx.commit().await?;
        store::get_script(platform.db(), scope, input.script_id).await?.ok_or(ApiError::NotFound)
    }
}

/// `DELETE /workspaces/{workspace_id}/projects/{project_id}/scripts/{script_id}`
pub(crate) struct ScriptsDelete;

impl Operation for ScriptsDelete {
    type Input = ScriptPath;
    type Output = NoContent;
    const ID: &'static str = "scripts.delete";
    const METHOD: Method = Method::Delete;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/scripts/{script_id}";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Delete a script with its targets and recorded runs";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["scripts"];

    async fn call(&self, cx: OpCtx, input: ScriptPath) -> Result<NoContent, ApiError> {
        let mut tx = cx.write().await?;
        let found = store::delete_script(&mut tx, cx.project_scope()?, input.script_id).await?;
        tx.commit().await?;
        if found { Ok(NoContent) } else { Err(ApiError::NotFound) }
    }
}
