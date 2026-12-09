//! Script rows.

use bizkit_core::db::{Db, ProjectScope};
use bizkit_core::time::UnixMillis;
use sqlx::{SqliteConnection, SqliteExecutor};

use super::SaveError;
use super::runs::newest_runs;
use crate::domain::{Script, ScriptId, ScriptSummary};

/// The item that owns scripts, and the hook point of one of them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Owner<'a> {
    pub kind: &'a str,
    pub id: &'a str,
}

/// A script to create.
#[derive(Debug)]
pub(crate) struct NewScript<'a> {
    pub owner: Owner<'a>,
    pub hook: &'a str,
    pub name: &'a str,
    pub source: &'a str,
    pub enabled: bool,
}

/// Changes to a script. `None` leaves a field alone.
#[derive(Debug, Default)]
pub(crate) struct ScriptPatch<'a> {
    pub name: Option<&'a str>,
    pub source: Option<&'a str>,
    pub enabled: Option<bool>,
}

/// What a run needs of a script.
#[derive(Debug, Clone)]
pub(crate) struct Runnable {
    pub id: ScriptId,
    pub source: String,
}

/// The scripts of one item, by hook point, each with its newest run.
pub(crate) async fn list_scripts(
    db: &Db,
    scope: &ProjectScope,
    owner: Owner<'_>,
) -> anyhow::Result<Vec<ScriptSummary>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let rows = sqlx::query!(
        r#"SELECT id AS "id: ScriptId", target_kind, target_id, hook, name,
                  enabled AS "enabled: bool",
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM scripts
           WHERE workspace_id = ? AND project_id = ? AND target_kind = ? AND target_id = ?
           ORDER BY hook"#,
        workspace_id,
        project_id,
        owner.kind,
        owner.id
    )
    .fetch_all(db.read())
    .await?;
    let mut last_runs = newest_runs(db, scope, owner).await?;
    Ok(rows
        .into_iter()
        .map(|row| ScriptSummary {
            last_run: last_runs.remove(&row.id),
            id: row.id,
            target_kind: row.target_kind,
            target_id: row.target_id,
            hook: row.hook,
            name: row.name,
            enabled: row.enabled,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
        .collect())
}

pub(crate) async fn get_script(
    db: &Db,
    scope: &ProjectScope,
    id: ScriptId,
) -> sqlx::Result<Option<Script>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_as!(
        Script,
        r#"SELECT id AS "id: ScriptId", target_kind, target_id, hook, name, source,
                  enabled AS "enabled: bool",
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM scripts WHERE workspace_id = ? AND project_id = ? AND id = ?"#,
        workspace_id,
        project_id,
        id
    )
    .fetch_optional(db.read())
    .await
}

/// [`SaveError::OwnerHookTaken`] when the item already has a script on the
/// hook point.
pub(crate) async fn create_script(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    new: &NewScript<'_>,
    now: UnixMillis,
) -> Result<ScriptId, SaveError> {
    let id = ScriptId::new();
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let inserted = sqlx::query!(
        "INSERT INTO scripts (id, workspace_id, project_id, target_kind, target_id, hook, name,
                              source, enabled, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        workspace_id,
        project_id,
        new.owner.kind,
        new.owner.id,
        new.hook,
        new.name,
        new.source,
        new.enabled,
        now,
        now
    )
    .execute(conn)
    .await;
    match inserted {
        Ok(_) => Ok(id),
        Err(sqlx::Error::Database(err)) if err.is_unique_violation() => {
            Err(SaveError::OwnerHookTaken)
        }
        Err(err) => Err(err.into()),
    }
}

/// Applies `patch`. False when the project has no such script.
pub(crate) async fn update_script(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    id: ScriptId,
    (patch, now): (&ScriptPatch<'_>, UnixMillis),
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let done = sqlx::query!(
        "UPDATE scripts
         SET name = COALESCE(?, name), source = COALESCE(?, source),
             enabled = COALESCE(?, enabled), updated_at = ?
         WHERE workspace_id = ? AND project_id = ? AND id = ?",
        patch.name,
        patch.source,
        patch.enabled,
        now,
        workspace_id,
        project_id,
        id
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// False when the project has no such script. Its runs go with it.
pub(crate) async fn delete_script(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    id: ScriptId,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let done = sqlx::query!(
        "DELETE FROM scripts WHERE workspace_id = ? AND project_id = ? AND id = ?",
        workspace_id,
        project_id,
        id
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Deletes every script of a deleted item. The runs go with them.
pub(crate) async fn delete_for_owner(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    owner: Owner<'_>,
) -> sqlx::Result<()> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query!(
        "DELETE FROM scripts
         WHERE workspace_id = ? AND project_id = ? AND target_kind = ? AND target_id = ?",
        workspace_id,
        project_id,
        owner.kind,
        owner.id
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The item's enabled script on `hook`.
pub(crate) async fn enabled_id<'e>(
    executor: impl SqliteExecutor<'e>,
    scope: &ProjectScope,
    owner: Owner<'_>,
    hook: &str,
) -> sqlx::Result<Option<ScriptId>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_scalar!(
        r#"SELECT id AS "id: ScriptId"
           FROM scripts
           WHERE workspace_id = ? AND project_id = ? AND target_kind = ? AND target_id = ?
             AND hook = ? AND enabled = 1"#,
        workspace_id,
        project_id,
        owner.kind,
        owner.id,
        hook
    )
    .fetch_optional(executor)
    .await
}

/// The script of a job, when it still exists and is enabled.
pub(crate) async fn get_runnable(
    db: &Db,
    scope: &ProjectScope,
    id: ScriptId,
) -> sqlx::Result<Option<Runnable>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_as!(
        Runnable,
        r#"SELECT id AS "id: ScriptId", source
           FROM scripts
           WHERE workspace_id = ? AND project_id = ? AND id = ? AND enabled = 1"#,
        workspace_id,
        project_id,
        id
    )
    .fetch_optional(db.read())
    .await
}

/// The item's enabled script on a sync `hook`.
pub(crate) async fn sync_script(
    db: &Db,
    scope: &ProjectScope,
    owner: Owner<'_>,
    hook: &str,
) -> sqlx::Result<Option<Runnable>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_as!(
        Runnable,
        r#"SELECT id AS "id: ScriptId", source
           FROM scripts
           WHERE workspace_id = ? AND project_id = ? AND target_kind = ? AND target_id = ?
             AND hook = ? AND enabled = 1"#,
        workspace_id,
        project_id,
        owner.kind,
        owner.id,
        hook
    )
    .fetch_optional(db.read())
    .await
}
