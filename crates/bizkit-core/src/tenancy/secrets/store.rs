//! Secret rows. Values are sealed before they get here.

use sqlx::SqliteConnection;

use super::domain::SecretInfo;
use crate::db::{Db, ProjectScope};
use crate::time::UnixMillis;

pub(super) async fn list(db: &Db, scope: &ProjectScope) -> sqlx::Result<Vec<SecretInfo>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_as!(
        SecretInfo,
        r#"SELECT name, created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM project_secrets WHERE workspace_id = ? AND project_id = ?
           ORDER BY name"#,
        workspace_id,
        project_id
    )
    .fetch_all(db.read())
    .await
}

/// Stores `sealed` under `name`, replacing an earlier value and keeping its
/// `created_at`. Returns the row's info.
pub(super) async fn put(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    name: &str,
    sealed: &[u8],
    now: UnixMillis,
) -> sqlx::Result<SecretInfo> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_as!(
        SecretInfo,
        r#"INSERT INTO project_secrets (workspace_id, project_id, name, sealed, created_at, updated_at)
           VALUES (?, ?, ?, ?, ?, ?)
           ON CONFLICT (project_id, name) DO UPDATE SET sealed = excluded.sealed,
                                                        updated_at = excluded.updated_at
           RETURNING name, created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis""#,
        workspace_id,
        project_id,
        name,
        sealed,
        now,
        now
    )
    .fetch_one(conn)
    .await
}

/// False when the project has no secret with that name.
pub(super) async fn delete(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    name: &str,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let done = sqlx::query!(
        "DELETE FROM project_secrets WHERE workspace_id = ? AND project_id = ? AND name = ?",
        workspace_id,
        project_id,
        name
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

pub(super) async fn get_sealed(
    db: &Db,
    scope: &ProjectScope,
    name: &str,
) -> sqlx::Result<Option<Vec<u8>>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_scalar!(
        "SELECT sealed FROM project_secrets WHERE workspace_id = ? AND project_id = ? AND name = ?",
        workspace_id,
        project_id,
        name
    )
    .fetch_optional(db.read())
    .await
}

pub(super) async fn all_sealed(
    db: &Db,
    scope: &ProjectScope,
) -> sqlx::Result<Vec<(String, Vec<u8>)>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let rows = sqlx::query!(
        "SELECT name, sealed FROM project_secrets WHERE workspace_id = ? AND project_id = ?
         ORDER BY name",
        workspace_id,
        project_id
    )
    .fetch_all(db.read())
    .await?;
    Ok(rows.into_iter().map(|row| (row.name, row.sealed)).collect())
}
