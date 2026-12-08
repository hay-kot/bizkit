//! Workspace operations.

use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::domain::{MyWorkspace, Workspace};
use super::store;
use crate::error::ApiError;
use crate::ids::WorkspaceId;
use crate::ops::{Access, Level, Method, NoContent, NoInput, OpCtx, Operation, Principal, Success};
use crate::validate::{FieldErrors, Validate, check_name, check_slug};

/// The signed-in user, or 401. Tokens never reach user operations.
pub(crate) const fn user_id(cx: &OpCtx) -> Result<crate::ids::UserId, ApiError> {
    match cx.principal() {
        Some(Principal::User(user)) => Ok(user.user_id),
        Some(Principal::Token(_)) | None => Err(ApiError::Unauthenticated),
    }
}

/// The caller's workspaces.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct WorkspaceList {
    /// By name.
    pub items: Vec<MyWorkspace>,
}

/// `GET /workspaces`
pub(crate) struct WorkspacesList;

impl Operation for WorkspacesList {
    type Input = NoInput;
    type Output = WorkspaceList;
    const ID: &'static str = "workspaces.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces";
    const ACCESS: Access = Access::User;
    const SUMMARY: &'static str = "List the signed-in user's workspaces";
    const TAGS: &'static [&'static str] = &["workspaces"];

    async fn call(&self, cx: OpCtx, _input: NoInput) -> Result<WorkspaceList, ApiError> {
        let items = store::list_for_user(cx.platform().db(), user_id(&cx)?).await?;
        Ok(WorkspaceList { items })
    }
}

/// The input of `workspaces.create`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateWorkspace {
    /// The display name, 1 to 120 characters. The slug comes from it.
    pub name: String,
}

impl Validate for CreateWorkspace {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        check_name(&mut errors, "name", &self.name);
        errors.into_result()
    }
}

/// `POST /workspaces`
pub(crate) struct WorkspacesCreate;

impl Operation for WorkspacesCreate {
    type Input = CreateWorkspace;
    type Output = MyWorkspace;
    const ID: &'static str = "workspaces.create";
    const METHOD: Method = Method::Post;
    const PATH: &'static str = "/workspaces";
    const ACCESS: Access = Access::User;
    const SUMMARY: &'static str = "Create a workspace; the caller becomes its admin";
    const SUCCESS: Success = Success::Created;
    const TAGS: &'static [&'static str] = &["workspaces"];

    async fn call(&self, cx: OpCtx, input: CreateWorkspace) -> Result<MyWorkspace, ApiError> {
        let creator = user_id(&cx)?;
        let mut tx = cx.write().await?;
        let workspace = store::create(&mut tx, input.name.trim(), creator, cx.now()).await?;
        tx.commit().await?;
        Ok(MyWorkspace { workspace, role: crate::ops::Role::Admin })
    }
}

/// The path of the workspace operations that take only its ID.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct InWorkspace {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
}

impl Validate for InWorkspace {}

/// `GET /workspaces/{workspace_id}`
pub(crate) struct WorkspacesGet;

impl Operation for WorkspacesGet {
    type Input = InWorkspace;
    type Output = Workspace;
    const ID: &'static str = "workspaces.get";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}";
    const ACCESS: Access = Access::Workspace(Level::Read);
    const SUMMARY: &'static str = "Get a workspace";
    const TAGS: &'static [&'static str] = &["workspaces"];

    async fn call(&self, cx: OpCtx, _input: InWorkspace) -> Result<Workspace, ApiError> {
        let scope = cx.workspace_scope()?;
        store::get(cx.platform().db(), scope).await?.ok_or(ApiError::NotFound)
    }
}

/// The input of `workspaces.update`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UpdateWorkspace {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// A new display name.
    pub name: Option<String>,
    /// A new slug: 2 to 48 lowercase letters, digits and dashes, starting
    /// with a letter. Links that use the old slug stop working.
    pub slug: Option<String>,
}

impl Validate for UpdateWorkspace {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if let Some(name) = &self.name {
            check_name(&mut errors, "name", name);
        }
        if let Some(slug) = &self.slug {
            check_slug(&mut errors, "slug", slug);
        }
        errors.into_result()
    }
}

/// `PATCH /workspaces/{workspace_id}`
pub(crate) struct WorkspacesUpdate;

impl Operation for WorkspacesUpdate {
    type Input = UpdateWorkspace;
    type Output = Workspace;
    const ID: &'static str = "workspaces.update";
    const METHOD: Method = Method::Patch;
    const PATH: &'static str = "/workspaces/{workspace_id}";
    const ACCESS: Access = Access::Workspace(Level::Admin);
    const SUMMARY: &'static str = "Rename a workspace or change its slug";
    const TAGS: &'static [&'static str] = &["workspaces"];
    const ERRORS: &'static [StatusCode] = &[StatusCode::CONFLICT];

    async fn call(&self, cx: OpCtx, input: UpdateWorkspace) -> Result<Workspace, ApiError> {
        let scope = cx.workspace_scope()?;
        let mut tx = cx.write().await?;
        let name = input.name.as_deref().map(str::trim);
        if !store::update(&mut tx, scope, name, input.slug.as_deref()).await? {
            return Err(ApiError::Conflict("that slug is taken".to_owned()));
        }
        tx.commit().await?;
        store::get(cx.platform().db(), scope).await?.ok_or(ApiError::NotFound)
    }
}

/// `DELETE /workspaces/{workspace_id}`
pub(crate) struct WorkspacesDelete;

impl Operation for WorkspacesDelete {
    type Input = InWorkspace;
    type Output = NoContent;
    const ID: &'static str = "workspaces.delete";
    const METHOD: Method = Method::Delete;
    const PATH: &'static str = "/workspaces/{workspace_id}";
    const ACCESS: Access = Access::Workspace(Level::Admin);
    const SUMMARY: &'static str = "Delete a workspace and everything in it";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["workspaces"];

    async fn call(&self, cx: OpCtx, _input: InWorkspace) -> Result<NoContent, ApiError> {
        let scope = cx.workspace_scope()?;
        let mut tx = cx.write().await?;
        store::delete(&mut tx, scope).await?;
        tx.commit().await?;
        Ok(NoContent)
    }
}
