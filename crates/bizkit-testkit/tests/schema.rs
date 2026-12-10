//! The core schema holds what the design says: unique keys, cascades and
//! strict types.

#[cfg(test)]
mod schema {
    use bizkit_core::db::{Db, Owned};
    use bizkit_core::ops::{Role, TokenLevel};
    use bizkit_testkit::TestApp;
    use sqlx::AssertSqlSafe;
    use sqlx::migrate::Migrator;

    async fn count(app: &TestApp, table: &str) -> i64 {
        sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(app.platform().db().read())
            .await
            .unwrap()
    }

    async fn run(app: &TestApp, sql: impl Into<String>) -> Result<(), sqlx::Error> {
        let mut tx = app.platform().db().write().await.unwrap();
        sqlx::query(AssertSqlSafe(sql.into())).execute(&mut *tx).await?;
        tx.commit().await.unwrap();
        Ok(())
    }

    #[tokio::test]
    async fn deleting_a_workspace_takes_everything_it_owns() {
        let app = TestApp::new().await;
        let admin = app.seed_user("admin@example.com").await;
        let keep = app.seed_user("keep@example.com").await;
        let ws = app.seed_workspace("gone", &[(admin.id, Role::Admin)]).await;
        let other = app.seed_workspace("stays", &[(keep.id, Role::Admin)]).await;
        app.seed_project(ws, "p").await;
        app.seed_project(other, "p").await;
        app.seed_token(ws, TokenLevel::Read, admin.id).await;
        app.seed_disabled_feature(ws, "forms").await;

        run(&app, &format!("DELETE FROM workspaces WHERE id = '{ws}'")).await.unwrap();

        for table in ["memberships", "projects", "api_tokens", "workspace_disabled_features"] {
            let remaining: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
                "SELECT count(*) FROM {table} WHERE workspace_id = '{ws}'"
            )))
            .fetch_one(app.platform().db().read())
            .await
            .unwrap();
            assert_eq!(remaining, 0, "{table} rows of the deleted workspace");
        }
        assert_eq!(count(&app, "projects").await, 1, "the other workspace keeps its project");
        assert_eq!(count(&app, "memberships").await, 1, "and its membership");
    }

    #[tokio::test]
    async fn deleting_a_user_ends_their_memberships_and_sessions() {
        let app = TestApp::new().await;
        let user = app.seed_user("u@example.com").await;
        let ws = app.seed_workspace("w", &[(user.id, Role::Admin)]).await;
        app.seed_token(ws, TokenLevel::Write, user.id).await;
        run(&app, &format!("DELETE FROM users WHERE id = '{}'", user.id)).await.unwrap();
        assert_eq!(count(&app, "memberships").await, 0, "memberships");
        assert_eq!(count(&app, "api_tokens").await, 0, "tokens the user made");
        assert_eq!(count(&app, "workspaces").await, 1, "the workspace stays");
    }

    #[tokio::test]
    async fn unique_keys_hold() {
        let app = TestApp::new().await;
        let user = app.seed_user("u@example.com").await;
        let ws = app.seed_workspace("w", &[(user.id, Role::Admin)]).await;
        app.seed_project(ws, "p").await;

        let again = |sql: String| async { run(&app, sql).await.unwrap_err().to_string() };
        let dup_slug = again(format!(
            "INSERT INTO projects (id, workspace_id, slug, name, created_at)
             VALUES ('0190a5d0-0000-7000-8000-000000000001', '{ws}', 'p', 'P', 0)"
        ))
        .await;
        assert!(dup_slug.contains("UNIQUE"), "a project slug is unique per workspace: {dup_slug}");
        let dup_ws = again("INSERT INTO workspaces (id, slug, name, created_at) VALUES ('0190a5d0-0000-7000-8000-000000000002', 'w', 'W', 0)".to_owned()).await;
        assert!(dup_ws.contains("UNIQUE"), "workspace slugs are unique: {dup_ws}");
        let dup_email = again(
            "INSERT INTO users (id, google_sub, email, name, hd, created_at, last_sign_in_at)
             VALUES ('0190a5d0-0000-7000-8000-000000000003', 'other-sub', 'u@example.com', 'U', 'example.com', 0, 0)"
                .to_owned(),
        )
        .await;
        assert!(dup_email.contains("UNIQUE"), "emails are unique: {dup_email}");
        let dup_member = again(format!(
            "INSERT INTO memberships (workspace_id, user_id, role, created_at)
             VALUES ('{ws}', '{}', 'member', 0)",
            user.id
        ))
        .await;
        assert!(
            dup_member.contains("UNIQUE"),
            "one membership per user and workspace: {dup_member}"
        );
    }

    #[tokio::test]
    async fn roles_and_levels_are_checked_and_columns_are_strict() {
        let app = TestApp::new().await;
        let user = app.seed_user("u@example.com").await;
        let ws = app.seed_workspace("w", &[]).await;
        let bad_role = run(
            &app,
            &format!(
                "INSERT INTO memberships (workspace_id, user_id, role, created_at)
                 VALUES ('{ws}', '{}', 'owner', 0)",
                user.id
            ),
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(bad_role.contains("CHECK"), "role is admin or member: {bad_role}");
        let bad_level = run(
            &app,
            &format!(
                "INSERT INTO api_tokens (id, workspace_id, name, display_prefix, secret_hash, level, created_by, created_at)
                 VALUES ('0190a5d0-0000-7000-8000-000000000004', '{ws}', 'n', 'bk_', 'h', 'admin', '{}', 0)",
                user.id
            ),
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(bad_level.contains("CHECK"), "a token is never admin: {bad_level}");
        let strict = run(
            &app,
            "INSERT INTO workspaces (id, slug, name, created_at)
             VALUES ('0190a5d0-0000-7000-8000-000000000005', 's', 'S', 'yesterday')",
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(strict.contains("INTEGER"), "times are integers: {strict}");
    }

    #[tokio::test]
    async fn sql_access_follows_the_seeded_rows() {
        let app = TestApp::new().await;
        let admin = app.seed_user("a@example.com").await;
        let member = app.seed_user("m@example.com").await;
        let stranger = app.seed_user("s@example.com").await;
        let ws =
            app.seed_workspace("w", &[(admin.id, Role::Admin), (member.id, Role::Member)]).await;
        let other = app.seed_workspace("o", &[]).await;
        let project = app.seed_project(ws, "p").await;
        app.seed_disabled_feature(ws, "forms").await;

        let access = app.platform().access();
        assert_eq!(access.role_of(ws, admin.id).await.unwrap(), Some(Role::Admin), "admin");
        assert_eq!(access.role_of(ws, member.id).await.unwrap(), Some(Role::Member), "member");
        assert_eq!(access.role_of(ws, stranger.id).await.unwrap(), None, "stranger");
        assert!(
            access.project_in_workspace(project, ws).await.unwrap(),
            "project in its workspace"
        );
        assert!(!access.project_in_workspace(project, other).await.unwrap(), "not in another");
        assert!(!access.feature_enabled(ws, "forms").await.unwrap(), "forms off");
        assert!(access.feature_enabled(ws, "feeds").await.unwrap(), "feeds on");
        assert!(access.feature_enabled(other, "forms").await.unwrap(), "forms on elsewhere");
    }

    #[tokio::test]
    async fn the_email_sign_in_migration_keeps_every_row() {
        const NEW: &str = "20261210000000";
        let source =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../bizkit-core/migrations");
        let old_dir = tempfile::tempdir().unwrap();
        for entry in std::fs::read_dir(&source).unwrap() {
            let name = entry.unwrap().file_name();
            if name.to_string_lossy().as_ref() < NEW {
                std::fs::copy(source.join(&name), old_dir.path().join(&name)).unwrap();
            }
        }
        let old = Migrator::new(old_dir.path()).await.unwrap();
        let data = tempfile::tempdir().unwrap();
        let db = Db::open(&data.path().join("bizkit.db")).await.unwrap();
        db.migrate(vec![Owned::new("core", old)]).await.unwrap();

        let mut tx = db.write().await.unwrap();
        for sql in [
            "INSERT INTO users (id, google_sub, email, name, hd, created_at, last_sign_in_at)
             VALUES ('u1', 'sub-1', ' Ada@Example.COM ', 'Ada', 'example.com', 1, 1)",
            "INSERT INTO sessions (id, user_id, token_hash, created_at, expires_at, last_seen_at)
             VALUES ('s1', 'u1', 'th', 1, 2, 1)",
            "INSERT INTO workspaces (id, slug, name, created_at) VALUES ('w1', 'w', 'W', 1)",
            "INSERT INTO memberships (workspace_id, user_id, role, created_at)
             VALUES ('w1', 'u1', 'admin', 1)",
            "INSERT INTO api_tokens (id, workspace_id, name, display_prefix, secret_hash, level, created_by, created_at)
             VALUES ('t1', 'w1', 'n', 'bk_', 'h', 'read', 'u1', 1)",
        ] {
            sqlx::query(sql).execute(&mut *tx).await.unwrap();
        }
        tx.commit().await.unwrap();

        db.migrate(bizkit_core::migrators(&[])).await.unwrap();

        for table in ["users", "sessions", "workspaces", "memberships", "api_tokens"] {
            let rows: i64 =
                sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
                    .fetch_one(db.read())
                    .await
                    .unwrap();
            assert_eq!(rows, 1, "{table} row survives the rebuild");
        }
        let broken = sqlx::query("PRAGMA foreign_key_check").fetch_all(db.read()).await.unwrap();
        assert!(broken.is_empty(), "no dangling foreign keys");
        let email: String = sqlx::query_scalar("SELECT email FROM users WHERE id = 'u1'")
            .fetch_one(db.read())
            .await
            .unwrap();
        assert_eq!(email, "ada@example.com", "email is trimmed and lowercase");
        let mut insert = db.write().await.unwrap();
        sqlx::query(
            "INSERT INTO users (id, google_sub, email, name, hd, created_at, last_sign_in_at)
             VALUES ('u2', NULL, 'bob@example.com', 'bob', NULL, 1, 1)",
        )
        .execute(&mut *insert)
        .await
        .unwrap();
        insert.commit().await.unwrap();
    }
}
