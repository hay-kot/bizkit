//! API token rows: lookup by secret, and the operations' queries.

use std::time::Duration;

use anyhow::Context as _;
use sqlx::SqliteConnection;

use super::secret::hash_secret;
use super::token::{API_TOKEN_PREFIX, NewToken};
use crate::db::Db;
use crate::ids::{TokenId, UserId, WorkspaceId};
use crate::ops::{TokenLevel, TokenPrincipal};
use crate::time::UnixMillis;

/// `last_used_at` moves at most this often.
const TOUCH_EVERY: Duration = Duration::from_hours(1);

/// The token a bearer `secret` names, if it is a live one. The query joins
/// the workspace, so a token can't outlive it even if a cascade were missed.
/// A first use in the last hour does not write; a later one records the time.
pub(crate) async fn resolve(
    db: &Db,
    secret: &str,
    now: UnixMillis,
) -> anyhow::Result<Option<TokenPrincipal>> {
    if !secret.starts_with(API_TOKEN_PREFIX) {
        return Ok(None);
    }
    let hash = hash_secret(secret);
    let Some(row) = sqlx::query!(
        r#"-- unscoped: a bearer secret is the only key; the workspace is read from the row
           SELECT t.id AS "id: TokenId", t.workspace_id AS "workspace_id: WorkspaceId",
                  t.level, t.expires_at AS "expires_at?: UnixMillis",
                  t.last_used_at AS "last_used_at?: UnixMillis"
           FROM api_tokens t JOIN workspaces w ON w.id = t.workspace_id
           WHERE t.secret_hash = ?"#,
        hash
    )
    .fetch_optional(db.read())
    .await?
    else {
        return Ok(None);
    };
    if row.expires_at.is_some_and(|expires_at| expires_at <= now) {
        return Ok(None);
    }
    let level = TokenLevel::parse(&row.level).context("reading a token level")?;
    let touch_after = i64::try_from(TOUCH_EVERY.as_millis()).unwrap_or(i64::MAX);
    if row.last_used_at.is_none_or(|used| now.0.saturating_sub(used.0) >= touch_after)
        && let Err(err) = touch(db, row.workspace_id, row.id, now).await
    {
        tracing::warn!(error = format!("{err:#}"), "recording a token use");
    }
    Ok(Some(TokenPrincipal { token_id: row.id, workspace_id: row.workspace_id, level }))
}

async fn touch(
    db: &Db,
    workspace_id: WorkspaceId,
    id: TokenId,
    now: UnixMillis,
) -> anyhow::Result<()> {
    let mut tx = db.write().await?;
    sqlx::query!(
        "UPDATE api_tokens SET last_used_at = ? WHERE workspace_id = ? AND id = ?",
        now,
        workspace_id,
        id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// An `api_tokens` row without its hash.
#[derive(Debug)]
pub(crate) struct TokenRow {
    pub(crate) id: TokenId,
    pub(crate) name: String,
    pub(crate) display_prefix: String,
    pub(crate) level: String,
    pub(crate) created_by: UserId,
    pub(crate) created_at: UnixMillis,
    pub(crate) expires_at: Option<UnixMillis>,
    pub(crate) last_used_at: Option<UnixMillis>,
}

/// The workspace's tokens, newest first.
pub(crate) async fn list(db: &Db, workspace_id: WorkspaceId) -> sqlx::Result<Vec<TokenRow>> {
    sqlx::query_as!(
        TokenRow,
        r#"SELECT id AS "id: TokenId", name, display_prefix, level,
                  created_by AS "created_by: UserId", created_at AS "created_at: UnixMillis",
                  expires_at AS "expires_at?: UnixMillis", last_used_at AS "last_used_at?: UnixMillis"
           FROM api_tokens WHERE workspace_id = ?
           ORDER BY created_at DESC, id DESC"#,
        workspace_id
    )
    .fetch_all(db.read())
    .await
}

/// One token of the workspace.
pub(crate) async fn find(
    db: &Db,
    workspace_id: WorkspaceId,
    id: TokenId,
) -> sqlx::Result<Option<TokenRow>> {
    sqlx::query_as!(
        TokenRow,
        r#"SELECT id AS "id: TokenId", name, display_prefix, level,
                  created_by AS "created_by: UserId", created_at AS "created_at: UnixMillis",
                  expires_at AS "expires_at?: UnixMillis", last_used_at AS "last_used_at?: UnixMillis"
           FROM api_tokens WHERE workspace_id = ? AND id = ?"#,
        workspace_id,
        id
    )
    .fetch_optional(db.read())
    .await
}

/// What `insert` needs.
#[derive(Debug)]
pub(crate) struct NewRow<'a> {
    pub(crate) id: TokenId,
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) name: &'a str,
    pub(crate) level: TokenLevel,
    pub(crate) created_by: UserId,
    pub(crate) created_at: UnixMillis,
    pub(crate) expires_at: Option<UnixMillis>,
}

/// Stores a token's hash and display prefix; the secret stays with the caller.
pub(crate) async fn insert(
    conn: &mut SqliteConnection,
    row: &NewRow<'_>,
    token: &NewToken,
) -> sqlx::Result<()> {
    let level = row.level.as_str();
    sqlx::query!(
        "INSERT INTO api_tokens
           (id, workspace_id, name, display_prefix, secret_hash, level, created_by, created_at, expires_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        row.id,
        row.workspace_id,
        row.name,
        token.display_prefix,
        token.secret_hash,
        level,
        row.created_by,
        row.created_at,
        row.expires_at
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Deletes the token for good. False when the workspace has no such token.
pub(crate) async fn delete(
    conn: &mut SqliteConnection,
    workspace_id: WorkspaceId,
    id: TokenId,
) -> sqlx::Result<bool> {
    let done =
        sqlx::query!("DELETE FROM api_tokens WHERE workspace_id = ? AND id = ?", workspace_id, id)
            .execute(conn)
            .await?;
    Ok(done.rows_affected() > 0)
}
