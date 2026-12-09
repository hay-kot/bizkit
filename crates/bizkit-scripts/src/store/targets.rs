//! The entities each script binds to.

use std::collections::HashMap;

use bizkit_core::db::{Db, ProjectScope};
use sqlx::SqliteConnection;

use super::SaveError;
use crate::domain::ScriptId;

/// The targets of every script of the project, optionally on one hook point.
pub(super) async fn for_project(
    db: &Db,
    scope: &ProjectScope,
    hook: Option<&str>,
) -> sqlx::Result<HashMap<ScriptId, Vec<String>>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let rows = sqlx::query!(
        r#"SELECT script_id AS "script_id: ScriptId", target_id
           FROM script_targets
           WHERE workspace_id = ? AND project_id = ? AND (? IS NULL OR hook = ?)
           ORDER BY target_id"#,
        workspace_id,
        project_id,
        hook,
        hook
    )
    .fetch_all(db.read())
    .await?;
    let mut by_script: HashMap<ScriptId, Vec<String>> = HashMap::new();
    for row in rows {
        by_script.entry(row.script_id).or_default().push(row.target_id);
    }
    Ok(by_script)
}

pub(super) async fn for_script(
    db: &Db,
    scope: &ProjectScope,
    script_id: ScriptId,
) -> sqlx::Result<Vec<String>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_scalar!(
        "SELECT target_id FROM script_targets
         WHERE workspace_id = ? AND project_id = ? AND script_id = ?
         ORDER BY target_id",
        workspace_id,
        project_id,
        script_id
    )
    .fetch_all(db.read())
    .await
}

/// A script's hook point and whether its calls block a request, which the
/// target rows repeat.
#[derive(Debug, Clone, Copy)]
pub(super) struct Binding<'a> {
    pub(super) script_id: ScriptId,
    pub(super) hook: &'a str,
    pub(super) sync: bool,
}

/// Binds the script to `targets`. A second sync script on the same hook
/// point and entity is [`SaveError::SyncConflict`].
pub(super) async fn insert_all(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    binding: Binding<'_>,
    targets: &[String],
) -> Result<(), SaveError> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let Binding { script_id, hook, sync } = binding;
    for target in targets {
        let inserted = sqlx::query!(
            "INSERT INTO script_targets (workspace_id, project_id, script_id, hook, sync, target_id)
             VALUES (?, ?, ?, ?, ?, ?)",
            workspace_id,
            project_id,
            script_id,
            hook,
            sync,
            target
        )
        .execute(&mut *conn)
        .await;
        match inserted {
            Ok(_) => {}
            Err(sqlx::Error::Database(err)) if sync && err.is_unique_violation() => {
                let message = conflict_message(conn, scope, binding, targets).await?;
                return Err(SaveError::SyncConflict(message));
            }
            Err(err) => return Err(err.into()),
        }
    }
    Ok(())
}

/// Names the script and entity a unique violation hit, since SQLite's own
/// message names only columns.
async fn conflict_message(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    binding: Binding<'_>,
    targets: &[String],
) -> sqlx::Result<String> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let Binding { script_id, hook, .. } = binding;
    let taken = sqlx::query!(
        "SELECT t.target_id, s.name
         FROM script_targets t JOIN scripts s ON s.id = t.script_id
         WHERE t.workspace_id = ? AND t.project_id = ? AND t.hook = ? AND t.sync = 1
           AND t.script_id <> ?
         ORDER BY t.target_id",
        workspace_id,
        project_id,
        hook,
        script_id
    )
    .fetch_all(conn)
    .await?;
    let clash = taken.into_iter().find(|row| targets.contains(&row.target_id));
    Ok(match clash {
        Some(row) if row.target_id == crate::domain::ANY_ENTITY => format!(
            "{hook} runs one script at a time, and \"{}\" already runs for every entity",
            row.name
        ),
        Some(row) => format!(
            "{hook} runs one script at a time, and \"{}\" already runs for {}",
            row.name, row.target_id
        ),
        None => format!("{hook} runs one script at a time for each entity"),
    })
}

pub(super) async fn delete_for_script(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    script_id: ScriptId,
) -> sqlx::Result<()> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query!(
        "DELETE FROM script_targets WHERE workspace_id = ? AND project_id = ? AND script_id = ?",
        workspace_id,
        project_id,
        script_id
    )
    .execute(conn)
    .await?;
    Ok(())
}
