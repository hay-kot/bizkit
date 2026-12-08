//! Member operations.

use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;
use utoipa::ToSchema;

use super::domain::{Member, leaves_no_admin};
use super::store;
use crate::db::WorkspaceScope;
use crate::error::ApiError;
use crate::ids::{UserId, WorkspaceId};
use crate::ops::{Access, Level, Method, NoContent, OpCtx, Operation, Role, Success};
use crate::tenancy::workspaces::user_id;
use crate::validate::Validate;

const LAST_ADMIN: &str = "a workspace needs at least one admin";

/// The members of a workspace.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct MemberList {
    /// By email.
    pub items: Vec<Member>,
}

/// The input of `members.list`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct InWorkspace {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
}

impl Validate for InWorkspace {}

/// `GET /workspaces/{workspace_id}/members`
pub(crate) struct MembersList;

impl Operation for MembersList {
    type Input = InWorkspace;
    type Output = MemberList;
    const ID: &'static str = "members.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/members";
    const ACCESS: Access = Access::Workspace(Level::Read);
    const SUMMARY: &'static str = "List the workspace's members";
    const TAGS: &'static [&'static str] = &["members"];

    async fn call(&self, cx: OpCtx, _input: InWorkspace) -> Result<MemberList, ApiError> {
        let items = store::list(cx.platform().db(), cx.workspace_scope()?).await?;
        Ok(MemberList { items })
    }
}

/// Checks the change against the last-admin rule inside the write
/// transaction, so two concurrent changes can't both pass it.
async fn apply(
    conn: &mut SqliteConnection,
    scope: &WorkspaceScope,
    target: UserId,
    next: Option<Role>,
) -> Result<(), ApiError> {
    let current = store::role_of(conn, scope, target).await?.ok_or(ApiError::NotFound)?;
    let admins = store::admin_count(conn, scope).await?;
    if leaves_no_admin(admins, current, next) {
        return Err(ApiError::Conflict(LAST_ADMIN.to_owned()));
    }
    match next {
        Some(role) => store::set_role(conn, scope, target, role).await?,
        None => store::remove(conn, scope, target).await?,
    }
    Ok(())
}

/// The input of `members.update`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UpdateMember {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The member.
    pub user_id: UserId,
    /// The new role.
    pub role: Role,
}

impl Validate for UpdateMember {}

/// `PATCH /workspaces/{workspace_id}/members/{user_id}`
pub(crate) struct MembersUpdate;

impl Operation for MembersUpdate {
    type Input = UpdateMember;
    type Output = NoContent;
    const ID: &'static str = "members.update";
    const METHOD: Method = Method::Patch;
    const PATH: &'static str = "/workspaces/{workspace_id}/members/{user_id}";
    const ACCESS: Access = Access::Workspace(Level::Admin);
    const SUMMARY: &'static str = "Change a member's role";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["members"];
    const ERRORS: &'static [StatusCode] = &[StatusCode::CONFLICT];

    async fn call(&self, cx: OpCtx, input: UpdateMember) -> Result<NoContent, ApiError> {
        let scope = cx.workspace_scope()?;
        let mut tx = cx.write().await?;
        apply(&mut tx, scope, input.user_id, Some(input.role)).await?;
        tx.commit().await?;
        Ok(NoContent)
    }
}

/// The input of `members.remove`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RemoveMember {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The member to remove.
    pub user_id: UserId,
}

impl Validate for RemoveMember {}

/// `DELETE /workspaces/{workspace_id}/members/{user_id}`
pub(crate) struct MembersRemove;

impl Operation for MembersRemove {
    type Input = RemoveMember;
    type Output = NoContent;
    const ID: &'static str = "members.remove";
    const METHOD: Method = Method::Delete;
    const PATH: &'static str = "/workspaces/{workspace_id}/members/{user_id}";
    const ACCESS: Access = Access::Workspace(Level::Admin);
    const SUMMARY: &'static str = "Remove a member from the workspace";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["members"];
    const ERRORS: &'static [StatusCode] = &[StatusCode::CONFLICT];

    async fn call(&self, cx: OpCtx, input: RemoveMember) -> Result<NoContent, ApiError> {
        let scope = cx.workspace_scope()?;
        let mut tx = cx.write().await?;
        apply(&mut tx, scope, input.user_id, None).await?;
        tx.commit().await?;
        Ok(NoContent)
    }
}

/// The input of `members.leave`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LeaveWorkspace {
    /// The workspace to leave.
    pub workspace_id: WorkspaceId,
}

impl Validate for LeaveWorkspace {}

/// `POST /workspaces/{workspace_id}/leave`
pub(crate) struct MembersLeave;

impl Operation for MembersLeave {
    type Input = LeaveWorkspace;
    type Output = NoContent;
    const ID: &'static str = "members.leave";
    const METHOD: Method = Method::Post;
    const PATH: &'static str = "/workspaces/{workspace_id}/leave";
    const ACCESS: Access = Access::User;
    const SUMMARY: &'static str = "Leave a workspace";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["members"];
    const ERRORS: &'static [StatusCode] = &[StatusCode::NOT_FOUND, StatusCode::CONFLICT];

    async fn call(&self, cx: OpCtx, input: LeaveWorkspace) -> Result<NoContent, ApiError> {
        let me = user_id(&cx)?;
        // The user acts on their own membership row. `apply` finds none for
        // a non-member and answers 404, so no access check is needed first.
        let scope = WorkspaceScope::new(input.workspace_id);
        let mut tx = cx.write().await?;
        apply(&mut tx, &scope, me, None).await?;
        tx.commit().await?;
        Ok(NoContent)
    }
}
