//! Create, read, change and delete scripts.

use bizkit_core::ApiError;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, NoContent, OpCtx, Operation, Success};
use bizkit_core::validate::{FieldErrors, Validate, check_name};
use http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::check::{check_loads, known_point, resolve_owner};
use crate::domain::{Script, ScriptId, ScriptSummary, check_source};
use crate::runner::ScriptsRunner;
use crate::store::{self, NewScript, Owner, SaveError, ScriptPatch};

fn save_error(err: SaveError) -> ApiError {
    match err {
        SaveError::OwnerHookTaken => {
            ApiError::Conflict("the item already has a script on this hook point".to_owned())
        }
        SaveError::Db(err) => ApiError::Internal(err.into()),
    }
}

/// The scripts of one item.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ScriptList {
    /// By hook point, without their sources.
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
    /// The kind of the owning item, such as `forms.form`.
    pub target_kind: String,
    /// The ID of the owning item.
    pub target_id: String,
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
    const SUMMARY: &'static str = "List the scripts of one form or feed, one per hook point";
    const TAGS: &'static [&'static str] = &["scripts"];

    async fn call(&self, cx: OpCtx, input: ListScripts) -> Result<ScriptList, ApiError> {
        let owner = Owner { kind: &input.target_kind, id: input.target_id.trim() };
        let items = store::list_scripts(cx.platform().db(), cx.project_scope()?, owner).await?;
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
    const SUMMARY: &'static str = "Get a script with its source";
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
    /// The kind of the owning item, such as `forms.form`. It must be the
    /// kind of the hook point. It can't change later.
    pub target_kind: String,
    /// The ID of the owning item, which must be in the project. It can't
    /// change later. The script is deleted with the item.
    pub target_id: String,
    /// The hook point to run on, from `scripts.hooks.list`. It can't change
    /// later. An item has one script per hook point.
    pub hook: String,
    /// A display name, 1 to 120 characters. The hook point's ID when left
    /// out.
    pub name: Option<String>,
    /// The JavaScript module, at most 64 KiB, with a default export that
    /// takes the input and `ctx`.
    pub source: String,
    /// Whether the script runs. On when left out.
    pub enabled: Option<bool>,
}

impl Validate for CreateScript {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if let Some(name) = &self.name {
            check_name(&mut errors, "name", name);
        }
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
    const SUMMARY: &'static str = "Create the script of a form or feed on one of its hook points";
    const SUCCESS: Success = Success::Created;
    const TAGS: &'static [&'static str] = &["scripts"];
    const ERRORS: &'static [StatusCode] = &[StatusCode::CONFLICT];

    async fn call(&self, cx: OpCtx, input: CreateScript) -> Result<Script, ApiError> {
        let platform = cx.platform();
        let scope = cx.project_scope()?;
        let point = known_point(platform, &input.hook)?;
        let owner_id =
            resolve_owner(platform, scope, point, (&input.target_kind, &input.target_id)).await?;
        check_loads(&self.0, platform, &input.source).await?;
        let new = NewScript {
            owner: Owner { kind: &input.target_kind, id: &owner_id },
            hook: point.id,
            name: input.name.as_deref().map_or(point.id, str::trim),
            source: &input.source,
            enabled: input.enabled.unwrap_or(true),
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
        "Change a script's name, source or whether it runs; its owner and hook point are fixed";
    const TAGS: &'static [&'static str] = &["scripts"];

    async fn call(&self, cx: OpCtx, input: UpdateScript) -> Result<Script, ApiError> {
        let platform = cx.platform();
        let scope = cx.project_scope()?;
        if let Some(source) = &input.source {
            check_loads(&self.0, platform, source).await?;
        }
        let patch = ScriptPatch {
            name: input.name.as_deref().map(str::trim),
            source: input.source.as_deref(),
            enabled: input.enabled,
        };
        let mut tx = cx.write().await?;
        let found =
            store::update_script(&mut tx, scope, input.script_id, (&patch, cx.now())).await?;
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
    const SUMMARY: &'static str = "Delete a script with its recorded runs";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["scripts"];

    async fn call(&self, cx: OpCtx, input: ScriptPath) -> Result<NoContent, ApiError> {
        let mut tx = cx.write().await?;
        let found = store::delete_script(&mut tx, cx.project_scope()?, input.script_id).await?;
        tx.commit().await?;
        if found { Ok(NoContent) } else { Err(ApiError::NotFound) }
    }
}
