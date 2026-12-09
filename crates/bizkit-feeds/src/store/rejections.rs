//! Rejection rows.

use bizkit_core::db::ProjectScope;
use bizkit_core::time::UnixMillis;
use sqlx::types::Json;
use sqlx::{SqliteConnection, SqliteExecutor};

use crate::domain::{
    FeedId, FeedRejection, KEEP_REJECTIONS, NewRejection, RejectionId, header_map,
};

/// Records a rejection and drops the feed's older ones past the newest
/// [`KEEP_REJECTIONS`].
pub(crate) async fn record_rejection(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    feed_id: FeedId,
    new: &NewRejection<'_>,
) -> sqlx::Result<()> {
    let id = RejectionId::new();
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let headers = Json(new.headers);
    sqlx::query!(
        "INSERT INTO feed_rejections (id, workspace_id, project_id, feed_id, at, reason, headers)
         SELECT ?, workspace_id, project_id, id, ?, ?, ?
         FROM feeds WHERE workspace_id = ? AND project_id = ? AND id = ?",
        id,
        new.at,
        new.reason,
        headers,
        workspace_id,
        project_id,
        feed_id
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM feed_rejections
         WHERE workspace_id = ? AND feed_id = ? AND id NOT IN (
             SELECT id FROM feed_rejections WHERE workspace_id = ? AND feed_id = ?
             ORDER BY at DESC, id DESC LIMIT ?)",
        workspace_id,
        feed_id,
        workspace_id,
        feed_id,
        KEEP_REJECTIONS
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The feed's rejections, newest first.
pub(crate) async fn list_rejections(
    exec: impl SqliteExecutor<'_>,
    scope: &ProjectScope,
    feed_id: FeedId,
) -> sqlx::Result<Vec<FeedRejection>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let rows = sqlx::query!(
        r#"SELECT id AS "id: RejectionId", at AS "at: UnixMillis", reason,
                  headers AS "headers: Json<Vec<(String, String)>>"
           FROM feed_rejections
           WHERE workspace_id = ? AND project_id = ? AND feed_id = ?
           ORDER BY at DESC, id DESC LIMIT ?"#,
        workspace_id,
        project_id,
        feed_id,
        KEEP_REJECTIONS
    )
    .fetch_all(exec)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| FeedRejection {
            id: row.id,
            feed_id,
            at: row.at,
            reason: row.reason,
            headers: header_map(row.headers.0),
        })
        .collect())
}
