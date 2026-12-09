//! Feed rows.

use bizkit_core::db::{ProjectScope, WorkspaceScope};
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::time::UnixMillis;
use sqlx::types::Json;
use sqlx::{SqliteConnection, SqliteExecutor};

use crate::domain::{EventIdSource, FeedId, FeedRow, Verifier};

/// A feed to create.
#[derive(Debug)]
pub(crate) struct NewFeed<'a> {
    pub name: &'a str,
    pub public_key: &'a str,
    pub enabled: bool,
    pub verifier: &'a Verifier,
    pub event_id_from: Option<&'a EventIdSource>,
    pub max_body_bytes: i64,
    pub retention_days: Option<i64>,
    pub retention_count: Option<i64>,
}

pub(crate) async fn list_feeds(
    exec: impl SqliteExecutor<'_>,
    scope: &ProjectScope,
) -> sqlx::Result<Vec<FeedRow>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let rows = sqlx::query!(
        r#"SELECT id AS "id: FeedId", name, public_key, enabled AS "enabled: bool",
                  verifier AS "verifier: Json<Verifier>",
                  event_id_from AS "event_id_from: Json<EventIdSource>",
                  max_body_bytes, retention_days, retention_count,
                  key_rotated_at AS "key_rotated_at: UnixMillis",
                  created_at AS "created_at: UnixMillis",
                  updated_at AS "updated_at: UnixMillis"
           FROM feeds WHERE workspace_id = ? AND project_id = ?
           ORDER BY name COLLATE NOCASE, id"#,
        workspace_id,
        project_id
    )
    .fetch_all(exec)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| FeedRow {
            id: row.id,
            name: row.name,
            public_key: row.public_key,
            enabled: row.enabled,
            verifier: row.verifier.0,
            event_id_from: row.event_id_from.map(|json| json.0),
            max_body_bytes: row.max_body_bytes,
            retention_days: row.retention_days,
            retention_count: row.retention_count,
            key_rotated_at: row.key_rotated_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
        .collect())
}

pub(crate) async fn get_feed(
    exec: impl SqliteExecutor<'_>,
    scope: &ProjectScope,
    id: FeedId,
) -> sqlx::Result<Option<FeedRow>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let row = sqlx::query!(
        r#"SELECT id AS "id: FeedId", name, public_key, enabled AS "enabled: bool",
                  verifier AS "verifier: Json<Verifier>",
                  event_id_from AS "event_id_from: Json<EventIdSource>",
                  max_body_bytes, retention_days, retention_count,
                  key_rotated_at AS "key_rotated_at: UnixMillis",
                  created_at AS "created_at: UnixMillis",
                  updated_at AS "updated_at: UnixMillis"
           FROM feeds WHERE workspace_id = ? AND project_id = ? AND id = ?"#,
        workspace_id,
        project_id,
        id
    )
    .fetch_optional(exec)
    .await?;
    Ok(row.map(|row| FeedRow {
        id: row.id,
        name: row.name,
        public_key: row.public_key,
        enabled: row.enabled,
        verifier: row.verifier.0,
        event_id_from: row.event_id_from.map(|json| json.0),
        max_body_bytes: row.max_body_bytes,
        retention_days: row.retention_days,
        retention_count: row.retention_count,
        key_rotated_at: row.key_rotated_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }))
}

pub(crate) async fn create_feed(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    new: &NewFeed<'_>,
    now: UnixMillis,
) -> sqlx::Result<FeedId> {
    let id = FeedId::new();
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let verifier = Json(new.verifier);
    let event_id_from = new.event_id_from.map(Json);
    sqlx::query!(
        "INSERT INTO feeds (id, workspace_id, project_id, name, public_key, enabled, verifier,
                            event_id_from, max_body_bytes, retention_days, retention_count,
                            created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        workspace_id,
        project_id,
        new.name,
        new.public_key,
        new.enabled,
        verifier,
        event_id_from,
        new.max_body_bytes,
        new.retention_days,
        new.retention_count,
        now,
        now
    )
    .execute(conn)
    .await?;
    Ok(id)
}

/// Writes the changeable columns of `feed` back. False when the feed is gone.
pub(crate) async fn save_feed(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    feed: &FeedRow,
    now: UnixMillis,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let verifier = Json(&feed.verifier);
    let event_id_from = feed.event_id_from.as_ref().map(Json);
    let done = sqlx::query!(
        "UPDATE feeds SET name = ?, enabled = ?, verifier = ?, event_id_from = ?,
                          max_body_bytes = ?, retention_days = ?, retention_count = ?,
                          updated_at = ?
         WHERE workspace_id = ? AND project_id = ? AND id = ?",
        feed.name,
        feed.enabled,
        verifier,
        event_id_from,
        feed.max_body_bytes,
        feed.retention_days,
        feed.retention_count,
        now,
        workspace_id,
        project_id,
        feed.id
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Deletes the feed; its events go with it. False when it didn't exist.
pub(crate) async fn delete_feed(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    id: FeedId,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let done = sqlx::query!(
        "DELETE FROM feeds WHERE workspace_id = ? AND project_id = ? AND id = ?",
        workspace_id,
        project_id,
        id
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// The feed an ingest URL key names, with the workspace and project it
/// belongs to.
pub(crate) async fn find_by_public_key(
    exec: impl SqliteExecutor<'_>,
    key: &str,
) -> sqlx::Result<Option<(WorkspaceId, ProjectId, FeedId)>> {
    let row = sqlx::query!(
        r#"-- unscoped: the ingest key is the only key; the workspace is read from the row
           SELECT workspace_id AS "workspace_id: WorkspaceId",
                  project_id AS "project_id: ProjectId", id AS "id: FeedId"
           FROM feeds WHERE public_key = ?"#,
        key
    )
    .fetch_optional(exec)
    .await?;
    Ok(row.map(|row| (row.workspace_id, row.project_id, row.id)))
}

/// The workspace and project of a feed ID, for callers who know only the
/// feed. The caller's access check on that workspace comes next.
pub(crate) async fn find_by_id(
    exec: impl SqliteExecutor<'_>,
    id: FeedId,
) -> sqlx::Result<Option<(WorkspaceId, ProjectId)>> {
    let row = sqlx::query!(
        r#"-- unscoped: the alias route knows only the feed; the access check runs on the workspace this finds
           SELECT workspace_id AS "workspace_id: WorkspaceId",
                  project_id AS "project_id: ProjectId"
           FROM feeds WHERE id = ?"#,
        id
    )
    .fetch_optional(exec)
    .await?;
    Ok(row.map(|row| (row.workspace_id, row.project_id)))
}

/// Gives the feed a new ingest key at once; the old key finds nothing. False
/// when the feed is gone.
pub(crate) async fn rotate_key(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    id: FeedId,
    new_key: &str,
    now: UnixMillis,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let done = sqlx::query!(
        "UPDATE feeds SET public_key = ?, key_rotated_at = ?, updated_at = ?
         WHERE workspace_id = ? AND project_id = ? AND id = ?",
        new_key,
        now,
        now,
        workspace_id,
        project_id,
        id
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// The project and name of a feed in the workspace.
pub(crate) async fn find_in_workspace(
    exec: impl SqliteExecutor<'_>,
    scope: &WorkspaceScope,
    id: FeedId,
) -> sqlx::Result<Option<(ProjectId, String)>> {
    let workspace_id = scope.workspace_id();
    let row = sqlx::query!(
        r#"SELECT project_id AS "project_id: ProjectId", name
           FROM feeds WHERE workspace_id = ? AND id = ?"#,
        workspace_id,
        id
    )
    .fetch_optional(exec)
    .await?;
    Ok(row.map(|row| (row.project_id, row.name)))
}
