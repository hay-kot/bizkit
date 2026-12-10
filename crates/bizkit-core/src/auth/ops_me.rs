//! Operations on the signed-in user: who they are, their sessions and
//! sign-out. All need a session; API tokens get 401.

use axum::http::StatusCode;
use http::header::SET_COOKIE;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{cookie, session};
use crate::error::ApiError;
use crate::ids::{SessionId, UserId};
use crate::ops::{
    Access, Method, NoContent, NoInput, OpCtx, Operation, Principal, Success, UserPrincipal,
};
use crate::time::UnixMillis;
use crate::validate::Validate;

/// The caller as a session user, or 401.
const fn user(cx: &OpCtx) -> Result<&UserPrincipal, ApiError> {
    match cx.principal() {
        Some(Principal::User(user)) => Ok(user),
        Some(Principal::Token(_)) | None => Err(ApiError::Unauthenticated),
    }
}

/// The signed-in user.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct Me {
    /// The user.
    pub id: UserId,
    /// The email address Google reported at the last sign-in.
    pub email: String,
    /// The display name.
    pub name: String,
    /// The profile picture, if the account has one.
    pub picture_url: Option<String>,
    /// The Google Workspace domain. Absent for people who never signed in with Google.
    pub hd: Option<String>,
    /// When the account was first seen.
    pub created_at: UnixMillis,
    /// When the user last signed in.
    pub last_sign_in_at: UnixMillis,
}

/// `GET /me`
pub(crate) struct MeGet;

impl Operation for MeGet {
    type Input = NoInput;
    type Output = Me;
    const ID: &'static str = "me.get";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/me";
    const ACCESS: Access = Access::User;
    const SUMMARY: &'static str = "Get the signed-in user";
    const TAGS: &'static [&'static str] = &["me"];

    async fn call(&self, cx: OpCtx, _input: NoInput) -> Result<Me, ApiError> {
        let user_id = user(&cx)?.user_id;
        let row = sqlx::query!(
            r#"SELECT id AS "id: UserId", email, name, picture_url, hd,
                      created_at AS "created_at: UnixMillis",
                      last_sign_in_at AS "last_sign_in_at: UnixMillis"
               FROM users WHERE id = ?"#,
            user_id
        )
        .fetch_optional(cx.platform().db().read())
        .await?
        .ok_or(ApiError::Unauthenticated)?;
        Ok(Me {
            id: row.id,
            email: row.email,
            name: row.name,
            picture_url: row.picture_url,
            hd: row.hd,
            created_at: row.created_at,
            last_sign_in_at: row.last_sign_in_at,
        })
    }
}

/// One of the user's sessions.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct SessionView {
    /// The session.
    pub id: SessionId,
    /// When the user signed in.
    pub created_at: UnixMillis,
    /// When the session ends unless it is used again.
    pub expires_at: UnixMillis,
    /// When the session last made a request, to the hour.
    pub last_seen_at: UnixMillis,
    /// The browser that signed in.
    pub user_agent: Option<String>,
    /// True for the session making this request.
    pub current: bool,
}

/// The user's sessions.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct SessionList {
    /// Newest first.
    pub items: Vec<SessionView>,
}

/// `GET /me/sessions`
pub(crate) struct SessionsList;

impl Operation for SessionsList {
    type Input = NoInput;
    type Output = SessionList;
    const ID: &'static str = "me.sessions.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/me/sessions";
    const ACCESS: Access = Access::User;
    const SUMMARY: &'static str = "List the signed-in user's sessions";
    const TAGS: &'static [&'static str] = &["me"];

    async fn call(&self, cx: OpCtx, _input: NoInput) -> Result<SessionList, ApiError> {
        let user = user(&cx)?;
        let rows = session::list(cx.platform().db(), user.user_id, cx.now()).await?;
        let items = rows
            .into_iter()
            .map(|row| SessionView {
                current: row.id == user.session_id,
                id: row.id,
                created_at: row.created_at,
                expires_at: row.expires_at,
                last_seen_at: row.last_seen_at,
                user_agent: row.user_agent,
            })
            .collect();
        Ok(SessionList { items })
    }
}

/// The input of `me.sessions.revoke`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RevokeSession {
    /// The session to end.
    pub session_id: SessionId,
}

impl Validate for RevokeSession {}

/// `DELETE /me/sessions/{session_id}`
pub(crate) struct SessionsRevoke;

impl Operation for SessionsRevoke {
    type Input = RevokeSession;
    type Output = NoContent;
    const ID: &'static str = "me.sessions.revoke";
    const METHOD: Method = Method::Delete;
    const PATH: &'static str = "/me/sessions/{session_id}";
    const ACCESS: Access = Access::User;
    const SUMMARY: &'static str = "End one of the signed-in user's sessions";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["me"];
    const ERRORS: &'static [StatusCode] = &[StatusCode::NOT_FOUND];

    async fn call(&self, cx: OpCtx, input: RevokeSession) -> Result<NoContent, ApiError> {
        let user_id = user(&cx)?.user_id;
        let mut tx = cx.write().await?;
        let found = session::delete(&mut tx, user_id, input.session_id).await?;
        tx.commit().await?;
        if found { Ok(NoContent) } else { Err(ApiError::NotFound) }
    }
}

/// `POST /auth/sign-out`
pub(crate) struct SignOut;

impl Operation for SignOut {
    type Input = NoInput;
    type Output = NoContent;
    const ID: &'static str = "auth.sign_out";
    const METHOD: Method = Method::Post;
    const PATH: &'static str = "/auth/sign-out";
    const ACCESS: Access = Access::User;
    const SUMMARY: &'static str = "End the current session and clear its cookie";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["auth"];

    async fn call(&self, cx: OpCtx, _input: NoInput) -> Result<NoContent, ApiError> {
        let user = user(&cx)?;
        let mut tx = cx.write().await?;
        session::delete(&mut tx, user.user_id, user.session_id).await?;
        tx.commit().await?;
        // Operations don't see the request's `Host`, which picks the cookie's
        // name when `public_url` is unset. Clearing both names is harmless.
        for secure in [true, false] {
            if let Some(clear) = cookie::clear(secure) {
                cx.append_response_header(SET_COOKIE, clear);
            }
        }
        Ok(NoContent)
    }
}
