//! The ALTCHA replay table.

use bizkit_core::db::ProjectScope;
use bizkit_core::time::UnixMillis;
use sqlx::SqliteConnection;

use crate::domain::FormId;
use crate::domain::altcha::VerifiedProof;

/// Records a solved challenge. False when it was already used.
pub(crate) async fn use_challenge(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    form_id: FormId,
    proof: &VerifiedProof,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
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

/// Deletes the challenges that expired before `now`, in every workspace.
pub(crate) async fn delete_expired(
    conn: &mut SqliteConnection,
    now: UnixMillis,
) -> sqlx::Result<u64> {
    let done = sqlx::query!(
        "-- unscoped: challenge cleanup runs across all workspaces
         DELETE FROM form_used_challenges WHERE expires_at < ?",
        now
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}
