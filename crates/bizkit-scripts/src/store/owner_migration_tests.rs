//! The migration from shared, multi-target scripts to scripts with one owner.

use sqlx::{Connection, Executor, SqliteConnection};

const OLD_SCHEMA: &str = include_str!("../../migrations/20261208190000_scripts.sql");
const OWNERS: &str = include_str!("../../migrations/20261209300000_script_owners.sql");

async fn old_database() -> SqliteConnection {
    let mut conn = SqliteConnection::connect("sqlite::memory:").await.unwrap();
    conn.execute(
        "CREATE TABLE workspaces (id TEXT NOT NULL PRIMARY KEY);
         CREATE TABLE projects (id TEXT NOT NULL PRIMARY KEY);
         INSERT INTO workspaces VALUES ('w');
         INSERT INTO projects VALUES ('p');",
    )
    .await
    .unwrap();
    sqlx::raw_sql(OLD_SCHEMA).execute(&mut conn).await.unwrap();
    conn
}

async fn old_script(conn: &mut SqliteConnection, id: &str, hook: &str, targets: &[&str]) {
    sqlx::query(
        "INSERT INTO scripts (id, workspace_id, project_id, hook, name, source, created_at, updated_at)
         VALUES (?, 'w', 'p', ?, 'n', 's', 1, 1)",
    )
    .bind(id)
    .bind(hook)
    .execute(&mut *conn)
    .await
    .unwrap();
    for target in targets {
        sqlx::query(
            "INSERT INTO script_targets (workspace_id, project_id, script_id, hook, sync, target_id)
             VALUES ('w', 'p', ?, ?, 0, ?)",
        )
        .bind(id)
        .bind(hook)
        .bind(target)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO script_runs (id, workspace_id, project_id, script_id, cause, status,
                                  duration_ms, logs, created_at)
         VALUES (?, 'w', 'p', ?, 'event', 'ok', 1, '[]', 1)",
    )
    .bind(format!("run-{id}"))
    .bind(id)
    .execute(&mut *conn)
    .await
    .unwrap();
}

#[tokio::test]
async fn scripts_with_one_concrete_target_keep_it_as_their_owner() {
    let mut conn = old_database().await;
    old_script(&mut conn, "a-form", "forms.submission_created", &["form-1"]).await;
    old_script(&mut conn, "b-form-check", "forms.pre_validate", &["form-1"]).await;
    old_script(&mut conn, "c-feed", "feeds.verify", &["feed-1"]).await;
    old_script(&mut conn, "d-every", "forms.submission_created", &["*"]).await;
    old_script(&mut conn, "e-several", "feeds.event_received", &["feed-1", "feed-2"]).await;
    old_script(&mut conn, "f-project-wide", "test.event", &["*"]).await;
    old_script(&mut conn, "g-unknown-hook", "gone.hook", &["x"]).await;
    old_script(&mut conn, "h-first", "feeds.event_received", &["feed-3"]).await;
    old_script(&mut conn, "i-second", "feeds.event_received", &["feed-3"]).await;

    sqlx::raw_sql(OWNERS).execute(&mut conn).await.unwrap();

    let kept: Vec<(String, String, String, String)> =
        sqlx::query_as("SELECT id, target_kind, target_id, hook FROM scripts ORDER BY id")
            .fetch_all(&mut conn)
            .await
            .unwrap();
    let row = |id: &str, kind: &str, target: &str, hook: &str| {
        (id.to_owned(), kind.to_owned(), target.to_owned(), hook.to_owned())
    };
    assert_eq!(
        kept,
        [
            row("a-form", "forms.form", "form-1", "forms.submission_created"),
            row("b-form-check", "forms.form", "form-1", "forms.pre_validate"),
            row("c-feed", "feeds.feed", "feed-1", "feeds.verify"),
            row("h-first", "feeds.feed", "feed-3", "feeds.event_received"),
        ],
        "scripts without one owner and later duplicates are gone"
    );
    let runs: Vec<String> = sqlx::query_scalar("SELECT script_id FROM script_runs ORDER BY id")
        .fetch_all(&mut conn)
        .await
        .unwrap();
    assert_eq!(runs, ["a-form", "b-form-check", "c-feed", "h-first"], "runs follow their script");

    let tables: Vec<String> =
        sqlx::query_scalar("SELECT name FROM sqlite_master WHERE name = 'script_targets'")
            .fetch_all(&mut conn)
            .await
            .unwrap();
    assert!(tables.is_empty(), "the targets table is dropped");
    let duplicate = sqlx::query(
        "INSERT INTO scripts (id, workspace_id, project_id, target_kind, target_id, hook, name,
                              source, created_at, updated_at)
         VALUES ('z', 'w', 'p', 'forms.form', 'form-1', 'forms.pre_validate', 'n', 's', 1, 1)",
    )
    .execute(&mut conn)
    .await
    .unwrap_err();
    assert!(
        duplicate.as_database_error().is_some_and(sqlx::error::DatabaseError::is_unique_violation),
        "one script per owner and hook point"
    );
}
