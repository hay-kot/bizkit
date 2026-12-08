//! Invite operations.

use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::domain::{Invite, LIFETIME, MAX_USES, new_token};
use super::store::{self, NewInvite};
use crate::auth::hash_secret;
use crate::error::ApiError;
use crate::ids::{InviteId, WorkspaceId};
use crate::ops::{Access, Level, Method, NoContent, OpCtx, Operation, Principal, Role, Success};
use crate::tenancy::workspaces::user_id;
use crate::validate::{FieldErrors, Validate};

/// The invites of a workspace.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct InviteList {
    /// Newest first, including revoked, expired and used-up ones.
    pub items: Vec<Invite>,
}

/// The input of `invites.list`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct InWorkspace {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
}

impl Validate for InWorkspace {}

/// `GET /workspaces/{workspace_id}/invites`
pub(crate) struct InvitesList;

impl Operation for InvitesList {
    type Input = InWorkspace;
    type Output = InviteList;
    const ID: &'static str = "invites.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/invites";
    const ACCESS: Access = Access::Workspace(Level::Admin);
    const SUMMARY: &'static str = "List the workspace's invites";
    const TAGS: &'static [&'static str] = &["invites"];

    async fn call(&self, cx: OpCtx, _input: InWorkspace) -> Result<InviteList, ApiError> {
        let items = store::list(cx.platform().db(), cx.workspace_scope()?, cx.now()).await?;
        Ok(InviteList { items })
    }
}

/// The input of `invites.create`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateInvite {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The role the invited user gets. Default `member`.
    pub role: Option<Role>,
    /// How many people may use the link, 1 to 50. Default 1.
    pub max_uses: Option<i64>,
}

impl Validate for CreateInvite {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if self.max_uses.is_some_and(|uses| !(1..=MAX_USES).contains(&uses)) {
            errors.add("max_uses", format!("must be 1 to {MAX_USES}"));
        }
        errors.into_result()
    }
}

/// A new invite and its link.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct CreatedInvite {
    /// The invite's record.
    pub invite: Invite,
    /// The link to give to the invited person. This answer is the only time
    /// it is shown.
    pub url: String,
}

/// `POST /workspaces/{workspace_id}/invites`
pub(crate) struct InvitesCreate;

impl Operation for InvitesCreate {
    type Input = CreateInvite;
    type Output = CreatedInvite;
    const ID: &'static str = "invites.create";
    const METHOD: Method = Method::Post;
    const PATH: &'static str = "/workspaces/{workspace_id}/invites";
    const ACCESS: Access = Access::Workspace(Level::Admin);
    const SUMMARY: &'static str = "Create an invite link; the link is shown once";
    const SUCCESS: Success = Success::Created;
    const TAGS: &'static [&'static str] = &["invites"];
    const ERRORS: &'static [StatusCode] = &[StatusCode::CONFLICT];

    async fn call(&self, cx: OpCtx, input: CreateInvite) -> Result<CreatedInvite, ApiError> {
        let Some(public_url) = &cx.platform().config().public_url else {
            return Err(ApiError::Conflict(
                "set public_url in the config to create invite links".to_owned(),
            ));
        };
        let Some(Principal::User(user)) = cx.principal() else {
            return Err(ApiError::Unauthenticated);
        };
        let scope = cx.workspace_scope()?;
        let now = cx.now();
        let token = new_token();
        let row = NewInvite {
            id: InviteId::new(),
            role: input.role.unwrap_or(Role::Member),
            created_by: user.user_id,
            created_at: now,
            expires_at: now.plus(LIFETIME),
            max_uses: input.max_uses.unwrap_or(1),
        };
        let mut tx = cx.write().await?;
        store::insert(&mut tx, scope, &row, &token).await?;
        tx.commit().await?;
        let url = format!("{}/invite/{}", public_url.as_str().trim_end_matches('/'), token.secret);
        let invite = store::list(cx.platform().db(), scope, now)
            .await?
            .into_iter()
            .find(|invite| invite.id == row.id)
            .ok_or_else(|| anyhow::anyhow!("the new invite is missing"))?;
        Ok(CreatedInvite { invite, url })
    }
}

/// The input of `invites.revoke`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RevokeInvite {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The invite to revoke.
    pub invite_id: InviteId,
}

impl Validate for RevokeInvite {}

/// `DELETE /workspaces/{workspace_id}/invites/{invite_id}`
pub(crate) struct InvitesRevoke;

impl Operation for InvitesRevoke {
    type Input = RevokeInvite;
    type Output = NoContent;
    const ID: &'static str = "invites.revoke";
    const METHOD: Method = Method::Delete;
    const PATH: &'static str = "/workspaces/{workspace_id}/invites/{invite_id}";
    const ACCESS: Access = Access::Workspace(Level::Admin);
    const SUMMARY: &'static str = "Revoke an invite; its link stops working";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["invites"];

    async fn call(&self, cx: OpCtx, input: RevokeInvite) -> Result<NoContent, ApiError> {
        let scope = cx.workspace_scope()?;
        let mut tx = cx.write().await?;
        let found = store::revoke(&mut tx, scope, input.invite_id, cx.now()).await?;
        tx.commit().await?;
        if found { Ok(NoContent) } else { Err(ApiError::NotFound) }
    }
}

/// The input of `invites.preview` and `invites.accept`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct WithToken {
    /// The token from the invite link.
    pub token: String,
}

impl Validate for WithToken {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if self.token.is_empty() || self.token.len() > 128 {
            errors.add("token", "must be 1 to 128 characters");
        }
        errors.into_result()
    }
}

/// What an invite link offers.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct InvitePreview {
    /// The workspace's name.
    pub workspace_name: String,
    /// The role the link gives.
    pub role: Role,
}

/// 429 when the client used up its invite budget.
fn limit(cx: &OpCtx) -> Result<(), ApiError> {
    cx.platform()
        .limits()
        .invites
        .allow(cx.client_key(), cx.now())
        .map_err(|retry_after_secs| ApiError::RateLimited { retry_after_secs })
}

/// `POST /invites/preview`
pub(crate) struct InvitesPreview;

impl Operation for InvitesPreview {
    type Input = WithToken;
    type Output = InvitePreview;
    const ID: &'static str = "invites.preview";
    const METHOD: Method = Method::Post;
    const PATH: &'static str = "/invites/preview";
    const ACCESS: Access = Access::Public;
    const SUMMARY: &'static str = "Show the workspace and role an invite link offers";
    const TAGS: &'static [&'static str] = &["invites"];
    const ERRORS: &'static [StatusCode] = &[StatusCode::NOT_FOUND, StatusCode::TOO_MANY_REQUESTS];

    async fn call(&self, cx: OpCtx, input: WithToken) -> Result<InvitePreview, ApiError> {
        limit(&cx)?;
        let found =
            store::find_by_token(cx.platform().db().read(), &hash_secret(&input.token), cx.now())
                .await?;
        match found {
            Some(found) if found.usable => {
                Ok(InvitePreview { workspace_name: found.workspace_name, role: found.role })
            }
            _ => Err(ApiError::NotFound),
        }
    }
}

/// What `invites.accept` did.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct Accepted {
    /// The workspace the user now belongs to.
    pub workspace_id: WorkspaceId,
    /// True when the user was a member already, so nothing changed.
    pub already_member: bool,
}

/// `POST /invites/accept`
pub(crate) struct InvitesAccept;

impl Operation for InvitesAccept {
    type Input = WithToken;
    type Output = Accepted;
    const ID: &'static str = "invites.accept";
    const METHOD: Method = Method::Post;
    const PATH: &'static str = "/invites/accept";
    const ACCESS: Access = Access::User;
    const SUMMARY: &'static str = "Join the workspace an invite link names";
    const TAGS: &'static [&'static str] = &["invites"];
    const ERRORS: &'static [StatusCode] = &[StatusCode::NOT_FOUND, StatusCode::TOO_MANY_REQUESTS];

    async fn call(&self, cx: OpCtx, input: WithToken) -> Result<Accepted, ApiError> {
        let me = user_id(&cx)?;
        limit(&cx)?;
        let now = cx.now();
        let mut tx = cx.write().await?;
        let found = store::find_by_token(&mut *tx, &hash_secret(&input.token), now)
            .await?
            .ok_or(ApiError::NotFound)?;
        if store::is_member(&mut tx, found.workspace_id, me).await? {
            return Ok(Accepted { workspace_id: found.workspace_id, already_member: true });
        }
        if !found.usable || !store::take_use(&mut tx, found.workspace_id, found.id, now).await? {
            return Err(ApiError::NotFound);
        }
        store::add_member(&mut tx, found.workspace_id, me, found.role, now).await?;
        tx.commit().await?;
        Ok(Accepted { workspace_id: found.workspace_id, already_member: false })
    }
}
