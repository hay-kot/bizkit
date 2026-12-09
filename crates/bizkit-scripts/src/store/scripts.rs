//! Script rows.

use bizkit_core::db::{Db, ProjectScope};
use bizkit_core::time::UnixMillis;
use sqlx::{SqliteConnection, SqliteExecutor};

use super::SaveError;
use super::targets::{self, Binding};
use crate::domain::{ANY_ENTITY, Script, ScriptId, ScriptSummary};

/// A script to create.
#[derive(Debug)]
pub(crate) struct NewScript<'a> {
    pub hook: &'a str,
    pub sync: bool,
    pub name: &'a str,
    pub source: &'a str,
    pub enabled: bool,
    pub targets: &'a [String],
}

/// Changes to a script. `None` leaves a field alone.
#[derive(Debug, Default)]
pub(crate) struct ScriptPatch<'a> {
    pub name: Option<&'a str>,
    pub source: Option<&'a str>,
    pub enabled: Option<bool>,
    pub targets: Option<&'a [String]>,
}

/// What a run needs of a script.
#[derive(Debug, Clone)]
pub(crate) struct Runnable {
    pub id: ScriptId,
    pub source: String,
}

pub(crate) async fn list_scripts(
    db: &Db,
    scope: &ProjectScope,
    hook: Option<&str>,
) -> sqlx::Result<Vec<ScriptSummary>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let rows = sqlx::query!(
        r#"SELECT id AS "id: ScriptId", hook, name, enabled AS "enabled: bool",
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM scripts
           WHERE workspace_id = ? AND project_id = ? AND (? IS NULL OR hook = ?)
           ORDER BY name COLLATE NOCASE, id"#,
        workspace_id,
        project_id,
        hook,
        hook
    )
    .fetch_all(db.read())
    .await?;
    let mut targets = targets::for_project(db, scope, hook).await?;
    Ok(rows
        .into_iter()
        .map(|row| ScriptSummary {
            targets: targets.remove(&row.id).unwrap_or_default(),
            id: row.id,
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
    let row = sqlx::query!(
        r#"SELECT id AS "id: ScriptId", hook, name, source, enabled AS "enabled: bool",
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM scripts WHERE workspace_id = ? AND project_id = ? AND id = ?"#,
        workspace_id,
        project_id,
        id
    )
    .fetch_optional(db.read())
    .await?;
    let Some(row) = row else { return Ok(None) };
    let targets = targets::for_script(db, scope, id).await?;
    Ok(Some(Script {
        id: row.id,
        hook: row.hook,
        name: row.name,
        source: row.source,
        enabled: row.enabled,
        targets,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }))
}

pub(crate) async fn create_script(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    new: &NewScript<'_>,
    now: UnixMillis,
) -> Result<ScriptId, SaveError> {
    let id = ScriptId::new();
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query!(
        "INSERT INTO scripts (id, workspace_id, project_id, hook, name, source, enabled,
                              created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        workspace_id,
        project_id,
        new.hook,
        new.name,
        new.source,
        new.enabled,
        now,
        now
    )
    .execute(&mut *conn)
    .await?;
    let binding = Binding { script_id: id, hook: new.hook, sync: new.sync };
    targets::insert_all(conn, scope, binding, new.targets).await?;
    Ok(id)
}

/// Applies `patch`. False when the project has no such script. `hook` and
/// `sync` are the script's own, which the target rows repeat.
pub(crate) async fn update_script(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    id: ScriptId,
    binding: (&str, bool),
    (patch, now): (&ScriptPatch<'_>, UnixMillis),
) -> Result<bool, SaveError> {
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
    .execute(&mut *conn)
    .await?;
    if done.rows_affected() == 0 {
        return Ok(false);
    }
    if let Some(new_targets) = patch.targets {
        targets::delete_for_script(conn, scope, id).await?;
        let (hook, sync) = binding;
        targets::insert_all(conn, scope, Binding { script_id: id, hook, sync }, new_targets)
            .await?;
    }
    Ok(true)
}

/// False when the project has no such script. Its targets and runs go with it.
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

/// The enabled scripts on `hook` that run for `entity`: those bound to it
/// and those bound to every entity.
pub(crate) async fn enabled_ids<'e>(
    executor: impl SqliteExecutor<'e>,
    scope: &ProjectScope,
    hook: &str,
    entity: Option<&str>,
) -> sqlx::Result<Vec<ScriptId>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_scalar!(
        r#"SELECT DISTINCT s.id AS "id: ScriptId"
           FROM scripts s JOIN script_targets t ON t.script_id = s.id
           WHERE s.workspace_id = ? AND s.project_id = ? AND s.hook = ? AND s.enabled = 1
             AND (t.target_id = ? OR t.target_id = ?)
           ORDER BY s.id"#,
        workspace_id,
        project_id,
        hook,
        ANY_ENTITY,
        entity
    )
    .fetch_all(executor)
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

/// The enabled sync script for `entity` on `hook`, else the one for every
/// entity.
pub(crate) async fn sync_script(
    db: &Db,
    scope: &ProjectScope,
    hook: &str,
    entity: Option<&str>,
) -> sqlx::Result<Option<Runnable>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_as!(
        Runnable,
        r#"SELECT s.id AS "id: ScriptId", s.source
           FROM scripts s JOIN script_targets t ON t.script_id = s.id
           WHERE s.workspace_id = ? AND s.project_id = ? AND s.hook = ? AND s.enabled = 1
             AND t.sync = 1 AND (t.target_id = ? OR t.target_id = ?)
           ORDER BY t.target_id = ?
           LIMIT 1"#,
        workspace_id,
        project_id,
        hook,
        entity,
        ANY_ENTITY,
        ANY_ENTITY
    )
    .fetch_optional(db.read())
    .await
}
