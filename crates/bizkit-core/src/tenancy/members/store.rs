//! Membership queries.

use anyhow::Context as _;
use sqlx::SqliteConnection;

use super::domain::Member;
use crate::db::{Db, WorkspaceScope};
use crate::ids::UserId;
use crate::ops::Role;
use crate::time::UnixMillis;

pub(super) async fn list(db: &Db, scope: &WorkspaceScope) -> anyhow::Result<Vec<Member>> {
    let id = scope.workspace_id();
    let rows = sqlx::query!(
        r#"SELECT m.user_id AS "user_id: UserId", u.email, u.name, u.picture_url, m.role,
                  m.created_at AS "created_at: UnixMillis"
           FROM memberships m JOIN users u ON u.id = m.user_id
           WHERE m.workspace_id = ?
           ORDER BY u.email, m.user_id"#,
        id
    )
    .fetch_all(db.read())
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(Member {
                user_id: row.user_id,
                email: row.email,
                name: row.name,
                picture_url: row.picture_url,
                role: Role::parse(&row.role).context("reading a role")?,
                joined_at: row.created_at,
            })
        })
        .collect()
}

pub(super) async fn role_of(
    conn: &mut SqliteConnection,
    scope: &WorkspaceScope,
    user_id: UserId,
) -> anyhow::Result<Option<Role>> {
    let id = scope.workspace_id();
    let role = sqlx::query_scalar!(
        "SELECT role FROM memberships WHERE workspace_id = ? AND user_id = ?",
        id,
        user_id
    )
    .fetch_optional(conn)
    .await?;
    role.as_deref().map(Role::parse).transpose()
}

pub(super) async fn admin_count(
    conn: &mut SqliteConnection,
    scope: &WorkspaceScope,
) -> sqlx::Result<i64> {
    let id = scope.workspace_id();
    sqlx::query_scalar!(
        "SELECT COUNT(*) FROM memberships WHERE workspace_id = ? AND role = 'admin'",
        id
    )
    .fetch_one(conn)
    .await
}

pub(super) async fn set_role(
    conn: &mut SqliteConnection,
    scope: &WorkspaceScope,
    user_id: UserId,
    role: Role,
) -> sqlx::Result<()> {
    let id = scope.workspace_id();
    let role = role.as_str();
    sqlx::query!(
        "UPDATE memberships SET role = ? WHERE workspace_id = ? AND user_id = ?",
        role,
        id,
        user_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub(super) async fn remove(
    conn: &mut SqliteConnection,
    scope: &WorkspaceScope,
    user_id: UserId,
) -> sqlx::Result<()> {
    let id = scope.workspace_id();
    sqlx::query!("DELETE FROM memberships WHERE workspace_id = ? AND user_id = ?", id, user_id)
        .execute(conn)
        .await?;
    Ok(())
}
