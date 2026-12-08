//! Invite queries.

use anyhow::Context as _;
use sqlx::{SqliteConnection, SqliteExecutor};

use super::domain::{Invite, NewToken, status};
use crate::db::{Db, WorkspaceScope};
use crate::ids::{InviteId, UserId, WorkspaceId};
use crate::ops::Role;
use crate::time::UnixMillis;

struct Row {
    id: InviteId,
    role: String,
    created_by: UserId,
    created_at: UnixMillis,
    expires_at: UnixMillis,
    max_uses: i64,
    uses: i64,
    revoked_at: Option<UnixMillis>,
}

impl Row {
    fn into_invite(self, now: UnixMillis) -> anyhow::Result<Invite> {
        Ok(Invite {
            status: status(self.revoked_at, self.expires_at, self.max_uses, self.uses, now),
            id: self.id,
            role: Role::parse(&self.role).context("reading a role")?,
            created_by: self.created_by,
            created_at: self.created_at,
            expires_at: self.expires_at,
            max_uses: self.max_uses,
            uses: self.uses,
            revoked_at: self.revoked_at,
        })
    }
}

pub(super) async fn list(
    db: &Db,
    scope: &WorkspaceScope,
    now: UnixMillis,
) -> anyhow::Result<Vec<Invite>> {
    let workspace_id = scope.workspace_id();
    let rows = sqlx::query_as!(
        Row,
        r#"SELECT id AS "id: InviteId", role, created_by AS "created_by: UserId",
                  created_at AS "created_at: UnixMillis", expires_at AS "expires_at: UnixMillis",
                  max_uses, uses, revoked_at AS "revoked_at: UnixMillis"
           FROM invites WHERE workspace_id = ?
           ORDER BY created_at DESC, id DESC"#,
        workspace_id
    )
    .fetch_all(db.read())
    .await?;
    rows.into_iter().map(|row| row.into_invite(now)).collect()
}

/// What `insert` needs.
#[derive(Debug)]
pub(super) struct NewInvite {
    pub(super) id: InviteId,
    pub(super) role: Role,
    pub(super) created_by: UserId,
    pub(super) created_at: UnixMillis,
    pub(super) expires_at: UnixMillis,
    pub(super) max_uses: i64,
}

pub(super) async fn insert(
    conn: &mut SqliteConnection,
    scope: &WorkspaceScope,
    invite: &NewInvite,
    token: &NewToken,
) -> sqlx::Result<()> {
    let workspace_id = scope.workspace_id();
    let role = invite.role.as_str();
    sqlx::query!(
        "INSERT INTO invites
           (id, workspace_id, token_hash, role, created_by, created_at, expires_at, max_uses)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        invite.id,
        workspace_id,
        token.hash,
        role,
        invite.created_by,
        invite.created_at,
        invite.expires_at,
        invite.max_uses
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Marks the invite revoked. False when the workspace has no such invite.
pub(super) async fn revoke(
    conn: &mut SqliteConnection,
    scope: &WorkspaceScope,
    id: InviteId,
    now: UnixMillis,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let done = sqlx::query!(
        "UPDATE invites SET revoked_at = COALESCE(revoked_at, ?) WHERE workspace_id = ? AND id = ?",
        now,
        workspace_id,
        id
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// An invite found by its token.
#[derive(Debug)]
pub(super) struct Found {
    pub(super) id: InviteId,
    pub(super) workspace_id: WorkspaceId,
    pub(super) workspace_name: String,
    pub(super) role: Role,
    pub(super) usable: bool,
}

/// Finds an invite by the hash of its token. The workspace comes from the
/// row, because the token arrives before anything names a workspace.
pub(super) async fn find_by_token(
    executor: impl SqliteExecutor<'_>,
    token_hash: &str,
    now: UnixMillis,
) -> anyhow::Result<Option<Found>> {
    let row = sqlx::query!(
        r#"-- unscoped: a public link's token is the only key; the workspace is read from the row
           SELECT i.id AS "id: InviteId", i.workspace_id AS "workspace_id: WorkspaceId",
                  w.name AS workspace_name, i.role,
                  i.expires_at AS "expires_at: UnixMillis", i.max_uses, i.uses,
                  i.revoked_at AS "revoked_at: UnixMillis"
           FROM invites i JOIN workspaces w ON w.id = i.workspace_id
           WHERE i.token_hash = ?"#,
        token_hash
    )
    .fetch_optional(executor)
    .await?;
    row.map(|row| {
        let state = status(row.revoked_at, row.expires_at, row.max_uses, row.uses, now);
        Ok(Found {
            id: row.id,
            workspace_id: row.workspace_id,
            workspace_name: row.workspace_name,
            role: Role::parse(&row.role).context("reading a role")?,
            usable: state == super::domain::InviteStatus::Active,
        })
    })
    .transpose()
}

pub(super) async fn is_member(
    conn: &mut SqliteConnection,
    workspace_id: WorkspaceId,
    user_id: UserId,
) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM memberships WHERE workspace_id = ? AND user_id = ?) AS "member: bool""#,
        workspace_id,
        user_id
    )
    .fetch_one(conn)
    .await
}

/// Takes one use of the invite. The conditions sit in the `UPDATE`, so two
/// accepts that race for the last use can't both win.
pub(super) async fn take_use(
    conn: &mut SqliteConnection,
    workspace_id: WorkspaceId,
    id: InviteId,
    now: UnixMillis,
) -> sqlx::Result<bool> {
    let done = sqlx::query!(
        "UPDATE invites SET uses = uses + 1
         WHERE workspace_id = ? AND id = ? AND uses < max_uses
           AND revoked_at IS NULL AND expires_at > ?",
        workspace_id,
        id,
        now
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected() == 1)
}

pub(super) async fn add_member(
    conn: &mut SqliteConnection,
    workspace_id: WorkspaceId,
    user_id: UserId,
    role: Role,
    now: UnixMillis,
) -> sqlx::Result<()> {
    let role = role.as_str();
    sqlx::query!(
        "INSERT INTO memberships (workspace_id, user_id, role, created_at) VALUES (?, ?, ?, ?)",
        workspace_id,
        user_id,
        role,
        now
    )
    .execute(conn)
    .await?;
    Ok(())
}
