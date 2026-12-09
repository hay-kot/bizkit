//! Server-held reader cursors.

use bizkit_core::db::ProjectScope;
use bizkit_core::time::UnixMillis;
use sqlx::{SqliteConnection, SqliteExecutor};

use crate::domain::FeedId;

/// The position `holder` stored for the feed, if any.
pub(crate) async fn get_cursor(
    exec: impl SqliteExecutor<'_>,
    scope: &ProjectScope,
    feed_id: FeedId,
    holder: &str,
) -> sqlx::Result<Option<i64>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_scalar!(
        "SELECT seq FROM feed_cursors
         WHERE workspace_id = ? AND project_id = ? AND feed_id = ? AND holder = ?",
        workspace_id,
        project_id,
        feed_id,
        holder
    )
    .fetch_optional(exec)
    .await
}

/// Stores `seq` as `holder`'s position, replacing an earlier one.
pub(crate) async fn put_cursor(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    feed_id: FeedId,
    holder: &str,
    (seq, now): (i64, UnixMillis),
) -> sqlx::Result<()> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query!(
        "INSERT INTO feed_cursors (workspace_id, project_id, feed_id, holder, seq, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (feed_id, holder) DO UPDATE SET seq = excluded.seq,
                                                     updated_at = excluded.updated_at",
        workspace_id,
        project_id,
        feed_id,
        holder,
        seq,
        now
    )
    .execute(conn)
    .await?;
    Ok(())
}
