//! The sources a feed mirrors.

use bizkit_core::db::ProjectScope;
use sqlx::{SqliteConnection, SqliteExecutor};

use crate::domain::{FeedId, FeedSource};

/// The sources of one feed, by kind and ID.
pub(crate) async fn list_for_feed(
    exec: impl SqliteExecutor<'_>,
    scope: &ProjectScope,
    feed_id: FeedId,
) -> sqlx::Result<Vec<FeedSource>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_as!(
        FeedSource,
        r#"SELECT feed_id AS "feed_id: FeedId", source_kind, source_id
           FROM feed_sources
           WHERE workspace_id = ? AND project_id = ? AND feed_id = ?
           ORDER BY source_kind, source_id"#,
        workspace_id,
        project_id,
        feed_id
    )
    .fetch_all(exec)
    .await
}

/// The feeds of the project that mirror one source.
pub(crate) async fn feeds_of_source(
    exec: impl SqliteExecutor<'_>,
    scope: &ProjectScope,
    kind: &str,
    id: &str,
) -> sqlx::Result<Vec<FeedSource>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_as!(
        FeedSource,
        r#"SELECT feed_id AS "feed_id: FeedId", source_kind, source_id
           FROM feed_sources
           WHERE workspace_id = ? AND project_id = ? AND source_kind = ? AND source_id = ?
           ORDER BY feed_id"#,
        workspace_id,
        project_id,
        kind,
        id
    )
    .fetch_all(exec)
    .await
}

/// Adds the source to the feed. A source the feed already mirrors stays as
/// it is. False when the feed is not in the project.
pub(crate) async fn add_source(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    feed_id: FeedId,
    kind: &str,
    id: &str,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let done = sqlx::query!(
        "INSERT INTO feed_sources (workspace_id, project_id, feed_id, source_kind, source_id)
         SELECT workspace_id, project_id, id, ?, ? FROM feeds
         WHERE workspace_id = ? AND project_id = ? AND id = ?
         ON CONFLICT (feed_id, source_kind, source_id) DO NOTHING",
        kind,
        id,
        workspace_id,
        project_id,
        feed_id
    )
    .execute(&mut *conn)
    .await?;
    if done.rows_affected() > 0 {
        return Ok(true);
    }
    let known = sqlx::query_scalar!(
        "SELECT 1 FROM feeds WHERE workspace_id = ? AND project_id = ? AND id = ?",
        workspace_id,
        project_id,
        feed_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(known.is_some())
}

/// Removes one source from a feed. False when the feed did not mirror it.
pub(crate) async fn remove_source(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    feed_id: FeedId,
    kind: &str,
    id: &str,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let done = sqlx::query!(
        "DELETE FROM feed_sources
         WHERE workspace_id = ? AND project_id = ? AND feed_id = ?
           AND source_kind = ? AND source_id = ?",
        workspace_id,
        project_id,
        feed_id,
        kind,
        id
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Removes the source from every feed. Runs when its owner deletes it.
pub(crate) async fn remove_source_everywhere(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    kind: &str,
    id: &str,
) -> sqlx::Result<u64> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let done = sqlx::query!(
        "DELETE FROM feed_sources
         WHERE workspace_id = ? AND project_id = ? AND source_kind = ? AND source_id = ?",
        workspace_id,
        project_id,
        kind,
        id
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}
