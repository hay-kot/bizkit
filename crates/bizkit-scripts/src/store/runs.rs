//! Recorded runs.

use bizkit_core::db::{Db, ProjectScope};
use bizkit_core::hooks::RunStatus;
use bizkit_core::time::UnixMillis;
use std::collections::HashMap;

use sqlx::SqliteConnection;

use super::Owner;

use crate::domain::{
    KEEP_RUNS, NewRun, RunId, ScriptId, ScriptRun, ScriptRunCause, ScriptRunSummary,
};

fn parse_status(text: &str) -> RunStatus {
    match text {
        "ok" => RunStatus::Ok,
        "timeout" => RunStatus::Timeout,
        "invalid_output" => RunStatus::InvalidOutput,
        "busy" => RunStatus::Busy,
        "error" => RunStatus::Error,
        other => {
            tracing::warn!(status = other, "a stored run has an unknown status");
            RunStatus::Error
        }
    }
}

fn parse_cause(text: &str) -> ScriptRunCause {
    ScriptRunCause::parse(text).unwrap_or_else(|| {
        tracing::warn!(cause = text, "a stored run has an unknown cause");
        ScriptRunCause::Event
    })
}

/// Stores a run and drops the script's runs beyond the newest
/// [`KEEP_RUNS`]. False, with nothing stored, when the script is gone.
pub(crate) async fn record_run(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    run: &NewRun,
    now: UnixMillis,
) -> anyhow::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let script_id = run.script_id;
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM scripts WHERE workspace_id = ? AND id = ?) AS "exists: bool""#,
        workspace_id,
        script_id
    )
    .fetch_one(&mut *conn)
    .await?;
    if !exists {
        return Ok(false);
    }
    let id = RunId::new();
    let cause = run.cause.as_str();
    let status = run.status.as_str();
    let attempt = run.attempt.map(i64::from);
    let logs = serde_json::to_string(&run.logs)?;
    let output = run.output.as_ref().map(serde_json::to_string).transpose()?;
    sqlx::query!(
        "INSERT INTO script_runs (id, workspace_id, project_id, script_id, cause, status, attempt,
                                  duration_ms, error, logs, output, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        workspace_id,
        project_id,
        script_id,
        cause,
        status,
        attempt,
        run.duration_ms,
        run.error,
        logs,
        output,
        now
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM script_runs
         WHERE workspace_id = ? AND script_id = ?
           AND id NOT IN (SELECT id FROM script_runs WHERE workspace_id = ? AND script_id = ?
                          ORDER BY created_at DESC, id DESC LIMIT ?)",
        workspace_id,
        script_id,
        workspace_id,
        script_id,
        KEEP_RUNS
    )
    .execute(conn)
    .await?;
    Ok(true)
}

/// The script's runs, newest first.
pub(crate) async fn list_runs(
    db: &Db,
    scope: &ProjectScope,
    script_id: ScriptId,
    limit: i64,
) -> anyhow::Result<Vec<ScriptRunSummary>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let rows = sqlx::query!(
        r#"SELECT id AS "id: RunId", cause, status, attempt, duration_ms, error,
                  created_at AS "created_at: UnixMillis"
           FROM script_runs
           WHERE workspace_id = ? AND project_id = ? AND script_id = ?
           ORDER BY created_at DESC, id DESC
           LIMIT ?"#,
        workspace_id,
        project_id,
        script_id,
        limit
    )
    .fetch_all(db.read())
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(ScriptRunSummary {
                id: row.id,
                script_id,
                cause: parse_cause(&row.cause),
                status: parse_status(&row.status),
                attempt: row.attempt.map(u32::try_from).transpose()?,
                duration_ms: row.duration_ms,
                error: row.error,
                created_at: row.created_at,
            })
        })
        .collect()
}

/// The newest run of each script of one item, by script. A window over the
/// owner's runs keeps the scripts list to one round trip; each script keeps
/// at most [`KEEP_RUNS`] runs, so the window stays small.
pub(super) async fn newest_runs(
    db: &Db,
    scope: &ProjectScope,
    owner: Owner<'_>,
) -> anyhow::Result<HashMap<ScriptId, ScriptRunSummary>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let rows = sqlx::query!(
        r#"SELECT id AS "id!: RunId", script_id AS "script_id!: ScriptId", cause AS "cause!",
                  status AS "status!", attempt, duration_ms AS "duration_ms!", error,
                  created_at AS "created_at!: UnixMillis"
           FROM (
               SELECT r.id, r.script_id, r.cause, r.status, r.attempt, r.duration_ms, r.error,
                      r.created_at,
                      ROW_NUMBER() OVER (
                          PARTITION BY r.script_id ORDER BY r.created_at DESC, r.id DESC
                      ) AS newest
               FROM script_runs r JOIN scripts s ON s.id = r.script_id
               WHERE r.workspace_id = ? AND r.project_id = ?
                 AND s.target_kind = ? AND s.target_id = ?
           )
           WHERE newest = 1"#,
        workspace_id,
        project_id,
        owner.kind,
        owner.id
    )
    .fetch_all(db.read())
    .await?;
    rows.into_iter()
        .map(|row| {
            let run = ScriptRunSummary {
                id: row.id,
                script_id: row.script_id,
                cause: parse_cause(&row.cause),
                status: parse_status(&row.status),
                attempt: row.attempt.map(u32::try_from).transpose()?,
                duration_ms: row.duration_ms,
                error: row.error,
                created_at: row.created_at,
            };
            Ok((run.script_id, run))
        })
        .collect()
}

pub(crate) async fn get_run(
    db: &Db,
    scope: &ProjectScope,
    script_id: ScriptId,
    id: RunId,
) -> anyhow::Result<Option<ScriptRun>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let row = sqlx::query!(
        r#"SELECT cause, status, attempt, duration_ms, error, logs, output,
                  created_at AS "created_at: UnixMillis"
           FROM script_runs
           WHERE workspace_id = ? AND project_id = ? AND script_id = ? AND id = ?"#,
        workspace_id,
        project_id,
        script_id,
        id
    )
    .fetch_optional(db.read())
    .await?;
    row.map(|row| {
        Ok(ScriptRun {
            id,
            script_id,
            cause: parse_cause(&row.cause),
            status: parse_status(&row.status),
            attempt: row.attempt.map(u32::try_from).transpose()?,
            duration_ms: row.duration_ms,
            error: row.error,
            logs: serde_json::from_str(&row.logs)?,
            output: row.output.as_deref().map(serde_json::from_str).transpose()?,
            created_at: row.created_at,
        })
    })
    .transpose()
}
