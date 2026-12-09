//! Event rows.

use bizkit_core::db::ProjectScope;
use bizkit_core::time::UnixMillis;
use sqlx::SqliteConnection;
use sqlx::SqliteExecutor;
use sqlx::types::Json;

use crate::domain::{EventId, FeedId, NewEvent, StoredEvent};

/// What [`append_event`] did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Appended {
    /// The event is stored at this `seq`.
    Stored(i64),
    /// The feed already holds an event with the same provider event ID.
    Duplicate,
    /// The feed is gone or disabled.
    FeedGone,
}

/// Stores `event` as the feed's next event: `next_seq` and the insert share
/// the caller's write transaction, so `seq` has no gaps. The connection must
/// be the single writer's.
pub(crate) async fn append_event(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    feed_id: FeedId,
    event: &NewEvent<'_>,
) -> sqlx::Result<Appended> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    if let Some(provider_event_id) = event.provider_event_id {
        let seen = sqlx::query_scalar!(
            r#"SELECT seq FROM feed_events
               WHERE workspace_id = ? AND feed_id = ? AND provider_event_id = ?"#,
            workspace_id,
            feed_id,
            provider_event_id
        )
        .fetch_optional(&mut *conn)
        .await?;
        if seen.is_some() {
            return Ok(Appended::Duplicate);
        }
    }
    let seq = sqlx::query_scalar!(
        r#"UPDATE feeds SET next_seq = next_seq + 1
           WHERE workspace_id = ? AND project_id = ? AND id = ? AND enabled = 1
           RETURNING next_seq - 1 AS "seq!: i64""#,
        workspace_id,
        project_id,
        feed_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    let Some(seq) = seq else { return Ok(Appended::FeedGone) };
    let headers = Json(event.headers);
    sqlx::query!(
        "INSERT INTO feed_events (workspace_id, project_id, feed_id, seq, id, received_at, origin,
                                  method, query, headers, content_type, body, provider_event_id,
                                  verified_by)
         VALUES (?, ?, ?, ?, ?, ?, 'http', ?, ?, ?, ?, ?, ?, ?)",
        workspace_id,
        project_id,
        feed_id,
        seq,
        event.id,
        event.received_at,
        event.method,
        event.query,
        headers,
        event.content_type,
        event.body,
        event.provider_event_id,
        event.verified_by
    )
    .execute(conn)
    .await?;
    Ok(Appended::Stored(seq))
}

/// Up to `limit` events with `seq` above `after`, oldest first.
pub(crate) async fn list_events(
    exec: impl SqliteExecutor<'_>,
    scope: &ProjectScope,
    feed_id: FeedId,
    after: i64,
    limit: i64,
) -> sqlx::Result<Vec<StoredEvent>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let rows = sqlx::query!(
        r#"SELECT seq, id AS "id: EventId", received_at AS "received_at: UnixMillis", origin,
                  method, query, headers AS "headers: Json<Vec<(String, String)>>",
                  content_type, body, provider_event_id, verified_by
           FROM feed_events
           WHERE workspace_id = ? AND project_id = ? AND feed_id = ? AND seq > ?
           ORDER BY seq LIMIT ?"#,
        workspace_id,
        project_id,
        feed_id,
        after,
        limit
    )
    .fetch_all(exec)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| StoredEvent {
            seq: row.seq,
            id: row.id,
            received_at: row.received_at,
            origin: row.origin,
            method: row.method,
            query: row.query,
            headers: row.headers.0,
            content_type: row.content_type,
            body: row.body,
            provider_event_id: row.provider_event_id,
            verified_by: row.verified_by,
        })
        .collect())
}

/// The `seq` of the feed's oldest stored event.
pub(crate) async fn oldest_seq(
    exec: impl SqliteExecutor<'_>,
    scope: &ProjectScope,
    feed_id: FeedId,
) -> sqlx::Result<Option<i64>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_scalar!(
        r#"SELECT MIN(seq) AS "oldest: i64" FROM feed_events
           WHERE workspace_id = ? AND project_id = ? AND feed_id = ?"#,
        workspace_id,
        project_id,
        feed_id
    )
    .fetch_one(exec)
    .await
}
