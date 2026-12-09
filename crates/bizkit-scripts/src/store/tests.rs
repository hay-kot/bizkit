//! The saved test cases of a script, kept as one JSON array on its row.

use bizkit_core::db::{Db, ProjectScope};
use bizkit_core::time::UnixMillis;
use sqlx::SqliteConnection;

use crate::domain::{ScriptId, TestCase};

/// The cases of a script. `None` when the project has no such script.
pub(crate) async fn get_cases(
    db: &Db,
    scope: &ProjectScope,
    id: ScriptId,
) -> anyhow::Result<Option<Vec<TestCase>>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let stored = sqlx::query_scalar!(
        "SELECT tests FROM scripts WHERE workspace_id = ? AND project_id = ? AND id = ?",
        workspace_id,
        project_id,
        id
    )
    .fetch_optional(db.read())
    .await?;
    stored.map(|json| Ok(serde_json::from_str(&json)?)).transpose()
}

/// Replaces the cases of a script. False when the project has no such
/// script.
pub(crate) async fn put_cases(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    id: ScriptId,
    (cases, now): (&[TestCase], UnixMillis),
) -> anyhow::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let json = serde_json::to_string(cases)?;
    let done = sqlx::query!(
        "UPDATE scripts SET tests = ?, updated_at = ?
         WHERE workspace_id = ? AND project_id = ? AND id = ?",
        json,
        now,
        workspace_id,
        project_id,
        id
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}
