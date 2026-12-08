//! Workspace queries.

use anyhow::Context as _;
use sqlx::SqliteConnection;

use super::domain::{MyWorkspace, Workspace};
use crate::db::{Db, WorkspaceScope};
use crate::ids::{UserId, WorkspaceId};
use crate::ops::Role;
use crate::tenancy::slug;
use crate::time::UnixMillis;

/// The user's workspaces, by name. Memberships are looked up by user, which
/// is why the query is unscoped.
pub(super) async fn list_for_user(db: &Db, user_id: UserId) -> anyhow::Result<Vec<MyWorkspace>> {
    let rows = sqlx::query!(
        r#"-- unscoped: lists the workspaces a user belongs to, across workspaces
           SELECT w.id AS "id: WorkspaceId", w.slug, w.name, w.created_at AS "created_at: UnixMillis",
                  m.role
           FROM memberships m JOIN workspaces w ON w.id = m.workspace_id
           WHERE m.user_id = ?
           ORDER BY w.name COLLATE NOCASE, w.id"#,
        user_id
    )
    .fetch_all(db.read())
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(MyWorkspace {
                workspace: Workspace {
                    id: row.id,
                    slug: row.slug,
                    name: row.name,
                    created_at: row.created_at,
                },
                role: Role::parse(&row.role).context("reading a role")?,
            })
        })
        .collect()
}

pub(super) async fn get(db: &Db, scope: &WorkspaceScope) -> sqlx::Result<Option<Workspace>> {
    let id = scope.workspace_id();
    sqlx::query_as!(
        Workspace,
        r#"SELECT id AS "id: WorkspaceId", slug, name, created_at AS "created_at: UnixMillis"
           FROM workspaces WHERE id = ?"#,
        id
    )
    .fetch_optional(db.read())
    .await
}

async fn slug_taken(conn: &mut SqliteConnection, candidate: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM workspaces WHERE slug = ?) AS "taken: bool""#,
        candidate
    )
    .fetch_one(conn)
    .await
}

/// Creates the workspace with a free slug made from `name` and makes
/// `creator` its admin.
pub(super) async fn create(
    conn: &mut SqliteConnection,
    name: &str,
    creator: UserId,
    now: UnixMillis,
) -> anyhow::Result<Workspace> {
    let id = WorkspaceId::new();
    let base = slug::from_name(name, "workspace");
    let mut chosen = None;
    for candidate in slug::candidates(&base).take(1000) {
        if !slug_taken(conn, &candidate).await? {
            chosen = Some(candidate);
            break;
        }
    }
    let slug = chosen.context("no free workspace slug")?;
    sqlx::query!(
        "INSERT INTO workspaces (id, slug, name, created_at) VALUES (?, ?, ?, ?)",
        id,
        slug,
        name,
        now
    )
    .execute(&mut *conn)
    .await?;
    let role = Role::Admin.as_str();
    sqlx::query!(
        "INSERT INTO memberships (workspace_id, user_id, role, created_at) VALUES (?, ?, ?, ?)",
        id,
        creator,
        role,
        now
    )
    .execute(&mut *conn)
    .await?;
    Ok(Workspace { id, slug, name: name.to_owned(), created_at: now })
}

/// Changes the name and, when given, the slug. False when the slug is taken.
pub(super) async fn update(
    conn: &mut SqliteConnection,
    scope: &WorkspaceScope,
    name: Option<&str>,
    new_slug: Option<&str>,
) -> sqlx::Result<bool> {
    let id = scope.workspace_id();
    if let Some(new_slug) = new_slug {
        let taken = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM workspaces WHERE slug = ? AND id <> ?) AS "taken: bool""#,
            new_slug,
            id
        )
        .fetch_one(&mut *conn)
        .await?;
        if taken {
            return Ok(false);
        }
    }
    sqlx::query!(
        "UPDATE workspaces SET name = COALESCE(?, name), slug = COALESCE(?, slug) WHERE id = ?",
        name,
        new_slug,
        id
    )
    .execute(conn)
    .await?;
    Ok(true)
}

/// Deletes the workspace; foreign keys take everything it owns with it.
pub(super) async fn delete(
    conn: &mut SqliteConnection,
    scope: &WorkspaceScope,
) -> sqlx::Result<()> {
    let id = scope.workspace_id();
    sqlx::query!("DELETE FROM workspaces WHERE id = ?", id).execute(conn).await?;
    Ok(())
}
