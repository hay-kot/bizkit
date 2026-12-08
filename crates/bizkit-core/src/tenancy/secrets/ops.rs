//! Secret operations. None of them returns a value.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::domain::{SecretInfo, check_name, check_value};
use crate::error::ApiError;
use crate::ids::{ProjectId, WorkspaceId};
use crate::ops::{Access, Level, Method, NoContent, OpCtx, Operation, Success};
use crate::validate::{FieldErrors, Validate};

/// The secrets of a project, by name.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct SecretList {
    /// Names and times, no values.
    pub items: Vec<SecretInfo>,
}

/// The input of `secrets.list`.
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

/// `GET /workspaces/{workspace_id}/projects/{project_id}/secrets`
pub(crate) struct SecretsList;

impl Operation for SecretsList {
    type Input = InProject;
    type Output = SecretList;
    const ID: &'static str = "secrets.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/secrets";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "List the names of the project's secrets";
    const TAGS: &'static [&'static str] = &["secrets"];

    async fn call(&self, cx: OpCtx, _input: InProject) -> Result<SecretList, ApiError> {
        let items = cx.platform().secrets().list(cx.project_scope()?).await?;
        Ok(SecretList { items })
    }
}

/// The input of `secrets.put`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PutSecret {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The name: A-Z, 0-9 and `_`, starting with a letter, at most 64.
    pub name: String,
    /// The value, 1 byte to 4 KiB. It is stored sealed and never shown again.
    pub value: String,
}

impl Validate for PutSecret {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        check_name(&mut errors, &self.name);
        check_value(&mut errors, &self.value);
        errors.into_result()
    }
}

/// `PUT /workspaces/{workspace_id}/projects/{project_id}/secrets/{name}`
pub(crate) struct SecretsPut;

impl Operation for SecretsPut {
    type Input = PutSecret;
    type Output = SecretInfo;
    const ID: &'static str = "secrets.put";
    const METHOD: Method = Method::Put;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/secrets/{name}";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Set a secret; the value is stored sealed and not shown again";
    const TAGS: &'static [&'static str] = &["secrets"];

    async fn call(&self, cx: OpCtx, input: PutSecret) -> Result<SecretInfo, ApiError> {
        let scope = cx.project_scope()?;
        let mut tx = cx.write().await?;
        let info = cx
            .platform()
            .secrets()
            .put(&mut tx, scope, (&input.name, &input.value), cx.now())
            .await?;
        tx.commit().await?;
        Ok(info)
    }
}

/// The input of `secrets.delete`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeleteSecret {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The secret's name.
    pub name: String,
}

impl Validate for DeleteSecret {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        check_name(&mut errors, &self.name);
        errors.into_result()
    }
}

/// `DELETE /workspaces/{workspace_id}/projects/{project_id}/secrets/{name}`
pub(crate) struct SecretsDelete;

impl Operation for SecretsDelete {
    type Input = DeleteSecret;
    type Output = NoContent;
    const ID: &'static str = "secrets.delete";
    const METHOD: Method = Method::Delete;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/secrets/{name}";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Delete a secret";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["secrets"];

    async fn call(&self, cx: OpCtx, input: DeleteSecret) -> Result<NoContent, ApiError> {
        let scope = cx.project_scope()?;
        let mut tx = cx.write().await?;
        let found = cx.platform().secrets().delete(&mut tx, scope, &input.name).await?;
        tx.commit().await?;
        if found { Ok(NoContent) } else { Err(ApiError::NotFound) }
    }
}
