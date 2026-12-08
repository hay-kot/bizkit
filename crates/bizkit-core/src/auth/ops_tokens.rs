//! API token operations. Managing tokens needs an admin session: a token
//! never reaches `Admin`, so a leaked token can't mint more.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::tokens::{self, NewRow, TokenRow};
use super::{NewToken, TokenExpiry};
use crate::error::ApiError;
use crate::ids::{TokenId, UserId, WorkspaceId};
use crate::ops::{
    Access, Level, Method, NoContent, OpCtx, Operation, Principal, Success, TokenLevel,
};
use crate::time::UnixMillis;
use crate::validate::{FieldErrors, Validate};

const MAX_NAME: usize = 64;

/// An API token, without its secret.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct TokenView {
    /// The token.
    pub id: TokenId,
    /// What the token is for.
    pub name: String,
    /// The first characters of the secret, to tell tokens apart.
    pub display_prefix: String,
    /// What the token may do.
    pub level: TokenLevel,
    /// The admin who made it.
    pub created_by: UserId,
    /// When it was made.
    pub created_at: UnixMillis,
    /// When it stops working, if it expires.
    pub expires_at: Option<UnixMillis>,
    /// When a request last used it, to the hour.
    pub last_used_at: Option<UnixMillis>,
}

fn view(row: TokenRow) -> Result<TokenView, ApiError> {
    Ok(TokenView {
        id: row.id,
        name: row.name,
        display_prefix: row.display_prefix,
        level: TokenLevel::parse(&row.level)?,
        created_by: row.created_by,
        created_at: row.created_at,
        expires_at: row.expires_at,
        last_used_at: row.last_used_at,
    })
}

/// The workspace to act in.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct InWorkspace {
    /// The workspace.
    #[expect(dead_code, reason = "authorization reads the workspace from the path")]
    pub workspace_id: WorkspaceId,
}

impl Validate for InWorkspace {}

/// The tokens of a workspace.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct TokenList {
    /// Newest first.
    pub items: Vec<TokenView>,
}

/// `GET /workspaces/{workspace_id}/tokens`
pub(crate) struct TokensList;

impl Operation for TokensList {
    type Input = InWorkspace;
    type Output = TokenList;
    const ID: &'static str = "tokens.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/tokens";
    const ACCESS: Access = Access::Workspace(Level::Admin);
    const SUMMARY: &'static str = "List the workspace's API tokens";
    const TAGS: &'static [&'static str] = &["tokens"];

    async fn call(&self, cx: OpCtx, _input: InWorkspace) -> Result<TokenList, ApiError> {
        let scope = cx.workspace_scope()?;
        let rows = tokens::list(cx.platform().db(), scope.workspace_id()).await?;
        Ok(TokenList { items: rows.into_iter().map(view).collect::<Result<_, _>>()? })
    }
}

/// The input of `tokens.create`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateToken {
    /// The workspace the token works in.
    #[expect(dead_code, reason = "authorization reads the workspace from the path")]
    pub workspace_id: WorkspaceId,
    /// What the token is for: 1 to 64 characters.
    pub name: String,
    /// `read` or `write`.
    pub level: TokenLevel,
    /// How long the token works.
    pub expires_in: TokenExpiry,
}

impl Validate for CreateToken {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME {
            errors.add("name", format!("must be 1 to {MAX_NAME} characters"));
        } else if name.chars().any(char::is_control) {
            errors.add("name", "must be one line");
        }
        errors.into_result()
    }
}

/// A new token and its secret.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct CreatedToken {
    /// The token's record.
    pub token: TokenView,
    /// The secret to send as `Authorization: Bearer <secret>`. This answer
    /// is the only time it is shown.
    pub secret: String,
}

/// `POST /workspaces/{workspace_id}/tokens`
pub(crate) struct TokensCreate;

impl Operation for TokensCreate {
    type Input = CreateToken;
    type Output = CreatedToken;
    const ID: &'static str = "tokens.create";
    const METHOD: Method = Method::Post;
    const PATH: &'static str = "/workspaces/{workspace_id}/tokens";
    const ACCESS: Access = Access::Workspace(Level::Admin);
    const SUMMARY: &'static str = "Create an API token and show its secret once";
    const SUCCESS: Success = Success::Created;
    const TAGS: &'static [&'static str] = &["tokens"];

    async fn call(&self, cx: OpCtx, input: CreateToken) -> Result<CreatedToken, ApiError> {
        let scope = cx.workspace_scope()?;
        let Some(Principal::User(user)) = cx.principal() else {
            return Err(ApiError::Unauthenticated);
        };
        let now = cx.now();
        let fresh = NewToken::generate();
        let row = NewRow {
            id: TokenId::new(),
            workspace_id: scope.workspace_id(),
            name: input.name.trim(),
            level: input.level,
            created_by: user.user_id,
            created_at: now,
            expires_at: input.expires_in.expires_at(now),
        };
        let mut tx = cx.write().await?;
        tokens::insert(&mut tx, &row, &fresh).await?;
        tx.commit().await?;
        let token = TokenView {
            id: row.id,
            name: row.name.to_owned(),
            display_prefix: fresh.display_prefix,
            level: row.level,
            created_by: row.created_by,
            created_at: now,
            expires_at: row.expires_at,
            last_used_at: None,
        };
        Ok(CreatedToken { token, secret: fresh.secret })
    }
}

/// The input of `tokens.revoke`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RevokeToken {
    /// The workspace.
    #[expect(dead_code, reason = "authorization reads the workspace from the path")]
    pub workspace_id: WorkspaceId,
    /// The token to delete.
    pub token_id: TokenId,
}

impl Validate for RevokeToken {}

/// `DELETE /workspaces/{workspace_id}/tokens/{token_id}`
pub(crate) struct TokensRevoke;

impl Operation for TokensRevoke {
    type Input = RevokeToken;
    type Output = NoContent;
    const ID: &'static str = "tokens.revoke";
    const METHOD: Method = Method::Delete;
    const PATH: &'static str = "/workspaces/{workspace_id}/tokens/{token_id}";
    const ACCESS: Access = Access::Workspace(Level::Admin);
    const SUMMARY: &'static str = "Delete an API token; it stops working at once";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["tokens"];

    async fn call(&self, cx: OpCtx, input: RevokeToken) -> Result<NoContent, ApiError> {
        let scope = cx.workspace_scope()?;
        let mut tx = cx.write().await?;
        let found = tokens::delete(&mut tx, scope.workspace_id(), input.token_id).await?;
        tx.commit().await?;
        if found { Ok(NoContent) } else { Err(ApiError::NotFound) }
    }
}

/// Who an API token is, as the token itself sees it.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct TokenSelf {
    /// The token.
    pub id: TokenId,
    /// What the token is for.
    pub name: String,
    /// The one workspace it works in.
    pub workspace_id: WorkspaceId,
    /// What it may do.
    pub level: TokenLevel,
}

/// `GET /workspaces/{workspace_id}/tokens/self`
pub(crate) struct TokensSelf;

impl Operation for TokensSelf {
    type Input = InWorkspace;
    type Output = TokenSelf;
    const ID: &'static str = "tokens.self";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/tokens/self";
    const ACCESS: Access = Access::Workspace(Level::Read);
    const SUMMARY: &'static str = "Describe the API token making this call";
    const TAGS: &'static [&'static str] = &["tokens"];

    async fn call(&self, cx: OpCtx, _input: InWorkspace) -> Result<TokenSelf, ApiError> {
        let Some(Principal::Token(token)) = cx.principal() else {
            return Err(ApiError::Forbidden("only an API token can call this".to_owned()));
        };
        let row = tokens::find(cx.platform().db(), token.workspace_id, token.token_id)
            .await?
            .ok_or(ApiError::Unauthenticated)?;
        Ok(TokenSelf {
            id: row.id,
            name: row.name,
            workspace_id: token.workspace_id,
            level: token.level,
        })
    }
}
