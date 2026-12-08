//! Project operations.

use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::domain::Project;
use super::store;
use crate::error::ApiError;
use crate::ids::{ProjectId, WorkspaceId};
use crate::ops::{Access, Level, Method, NoContent, OpCtx, Operation, Success};
use crate::validate::{FieldErrors, Validate, check_name, check_slug};

/// The projects of a workspace.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ProjectList {
    /// By name.
    pub items: Vec<Project>,
}

/// The input of `projects.list`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct InWorkspace {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
}

impl Validate for InWorkspace {}

/// `GET /workspaces/{workspace_id}/projects`
pub(crate) struct ProjectsList;

impl Operation for ProjectsList {
    type Input = InWorkspace;
    type Output = ProjectList;
    const ID: &'static str = "projects.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects";
    const ACCESS: Access = Access::Workspace(Level::Read);
    const SUMMARY: &'static str = "List the workspace's projects";
    const TAGS: &'static [&'static str] = &["projects"];

    async fn call(&self, cx: OpCtx, _input: InWorkspace) -> Result<ProjectList, ApiError> {
        let items = store::list(cx.platform().db(), cx.workspace_scope()?).await?;
        Ok(ProjectList { items })
    }
}

/// The input of `projects.create`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateProject {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The display name, 1 to 120 characters.
    pub name: String,
    /// The slug: 2 to 48 lowercase letters, digits and dashes, starting with
    /// a letter. Made from the name when left out.
    pub slug: Option<String>,
}

impl Validate for CreateProject {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        check_name(&mut errors, "name", &self.name);
        if let Some(slug) = &self.slug {
            check_slug(&mut errors, "slug", slug);
        }
        errors.into_result()
    }
}

/// `POST /workspaces/{workspace_id}/projects`
pub(crate) struct ProjectsCreate;

impl Operation for ProjectsCreate {
    type Input = CreateProject;
    type Output = Project;
    const ID: &'static str = "projects.create";
    const METHOD: Method = Method::Post;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects";
    const ACCESS: Access = Access::Workspace(Level::Write);
    const SUMMARY: &'static str = "Create a project";
    const SUCCESS: Success = Success::Created;
    const TAGS: &'static [&'static str] = &["projects"];
    const ERRORS: &'static [StatusCode] = &[StatusCode::CONFLICT];

    async fn call(&self, cx: OpCtx, input: CreateProject) -> Result<Project, ApiError> {
        let scope = cx.workspace_scope()?;
        let mut tx = cx.write().await?;
        let created =
            store::create(&mut tx, scope, input.name.trim(), input.slug.as_deref(), cx.now())
                .await?;
        let project = created.ok_or_else(|| ApiError::Conflict("that slug is taken".to_owned()))?;
        tx.commit().await?;
        Ok(project)
    }
}

/// The input of the operations that name one project.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct InProject {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
}

impl Validate for InProject {}

/// `GET /workspaces/{workspace_id}/projects/{project_id}`
pub(crate) struct ProjectsGet;

impl Operation for ProjectsGet {
    type Input = InProject;
    type Output = Project;
    const ID: &'static str = "projects.get";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "Get a project";
    const TAGS: &'static [&'static str] = &["projects"];

    async fn call(&self, cx: OpCtx, _input: InProject) -> Result<Project, ApiError> {
        store::get(cx.platform().db(), cx.project_scope()?).await?.ok_or(ApiError::NotFound)
    }
}

/// The input of `projects.update`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UpdateProject {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// A new display name.
    pub name: Option<String>,
    /// A new slug.
    pub slug: Option<String>,
}

impl Validate for UpdateProject {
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

/// `PATCH /workspaces/{workspace_id}/projects/{project_id}`
pub(crate) struct ProjectsUpdate;

impl Operation for ProjectsUpdate {
    type Input = UpdateProject;
    type Output = Project;
    const ID: &'static str = "projects.update";
    const METHOD: Method = Method::Patch;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Rename a project or change its slug";
    const TAGS: &'static [&'static str] = &["projects"];
    const ERRORS: &'static [StatusCode] = &[StatusCode::CONFLICT];

    async fn call(&self, cx: OpCtx, input: UpdateProject) -> Result<Project, ApiError> {
        let scope = cx.project_scope()?;
        let mut tx = cx.write().await?;
        let name = input.name.as_deref().map(str::trim);
        if !store::update(&mut tx, scope, name, input.slug.as_deref()).await? {
            return Err(ApiError::Conflict("that slug is taken".to_owned()));
        }
        tx.commit().await?;
        store::get(cx.platform().db(), scope).await?.ok_or(ApiError::NotFound)
    }
}

/// `DELETE /workspaces/{workspace_id}/projects/{project_id}`
pub(crate) struct ProjectsDelete;

impl Operation for ProjectsDelete {
    type Input = InProject;
    type Output = NoContent;
    const ID: &'static str = "projects.delete";
    const METHOD: Method = Method::Delete;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}";
    const ACCESS: Access = Access::Project(Level::Admin);
    const SUMMARY: &'static str = "Delete a project and everything in it";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["projects"];

    async fn call(&self, cx: OpCtx, _input: InProject) -> Result<NoContent, ApiError> {
        let mut tx = cx.write().await?;
        store::delete(&mut tx, cx.project_scope()?).await?;
        tx.commit().await?;
        Ok(NoContent)
    }
}
