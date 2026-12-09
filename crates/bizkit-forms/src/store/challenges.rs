//! The ALTCHA replay table.

use bizkit_core::db::ProjectScope;
use bizkit_core::time::UnixMillis;
use sqlx::SqliteConnection;

use crate::domain::FormId;
use crate::domain::altcha::VerifiedProof;

/// Records a solved challenge. False when it was already used. Expired rows
/// of the workspace go on the way, so the table stays small without a
/// periodic job.
pub(crate) async fn use_challenge(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    form_id: FormId,
    proof: &VerifiedProof,
    now: UnixMillis,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query!(
        "DELETE FROM form_used_challenges WHERE workspace_id = ? AND expires_at < ?",
        workspace_id,
        now
    )
    .execute(&mut *conn)
    .await?;
    let inserted = sqlx::query!(
        "INSERT INTO form_used_challenges (challenge, workspace_id, project_id, form_id, expires_at)
         VALUES (?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
        proof.challenge,
        workspace_id,
        project_id,
        form_id,
        proof.expires_at
    )
    .execute(conn)
    .await?;
    Ok(inserted.rows_affected() == 1)
}
