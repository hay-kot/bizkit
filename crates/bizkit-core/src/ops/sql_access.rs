//! [`AccessLookup`] over the memberships, projects and disabled-features tables.

use futures::future::BoxFuture;

use super::{AccessLookup, Role};
use crate::db::Db;
use crate::ids::{ProjectId, UserId, WorkspaceId};

/// Reads tenancy from the database. Every call is one indexed read.
#[derive(Debug, Clone)]
pub struct SqlAccess {
    db: Db,
}

impl SqlAccess {
    /// Reads through `db`'s read pool.
    #[must_use]
    pub const fn new(db: Db) -> Self {
        Self { db }
    }
}

impl AccessLookup for SqlAccess {
    fn role_of(
        &self,
        workspace_id: WorkspaceId,
        user_id: UserId,
    ) -> BoxFuture<'_, anyhow::Result<Option<Role>>> {
        Box::pin(async move {
            let role = sqlx::query_scalar!(
                "SELECT role FROM memberships WHERE workspace_id = ? AND user_id = ?",
                workspace_id,
                user_id
            )
            .fetch_optional(self.db.read())
            .await?;
            role.as_deref().map(Role::parse).transpose()
        })
    }

    fn project_in_workspace(
        &self,
        project_id: ProjectId,
        workspace_id: WorkspaceId,
    ) -> BoxFuture<'_, anyhow::Result<bool>> {
        Box::pin(async move {
            let found = sqlx::query_scalar!(
                r#"SELECT EXISTS (SELECT 1 FROM projects WHERE id = ? AND workspace_id = ?) AS "found: bool""#,
                project_id,
                workspace_id
            )
            .fetch_one(self.db.read())
            .await?;
            Ok(found)
        })
    }

    fn feature_enabled(
        &self,
        workspace_id: WorkspaceId,
        module: &str,
    ) -> BoxFuture<'_, anyhow::Result<bool>> {
        let module = module.to_owned();
        Box::pin(async move {
            let disabled = sqlx::query_scalar!(
                r#"SELECT EXISTS (SELECT 1 FROM workspace_disabled_features WHERE workspace_id = ? AND feature = ?) AS "disabled: bool""#,
                workspace_id,
                module
            )
            .fetch_one(self.db.read())
            .await?;
            Ok(!disabled)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn world() -> (tempfile::TempDir, Db) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("test.db")).await.unwrap();
        db.migrate(crate::migrators(&[])).await.unwrap();
        (dir, db)
    }

    async fn exec(db: &Db, sql: String) {
        let mut tx = db.write().await.unwrap();
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql)).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
    }

    #[tokio::test]
    async fn answers_from_the_tables() {
        let (_dir, db) = world().await;
        let (ws, other_ws) = (WorkspaceId::new(), WorkspaceId::new());
        let (admin, member, stranger) = (UserId::new(), UserId::new(), UserId::new());
        let project = ProjectId::new();
        exec(
            &db,
            format!(
                "INSERT INTO users (id, google_sub, email, name, hd, created_at, last_sign_in_at) VALUES
                   ('{admin}', 's1', 'a@x.test', 'A', 'x.test', 0, 0),
                   ('{member}', 's2', 'm@x.test', 'M', 'x.test', 0, 0);
                 INSERT INTO workspaces (id, slug, name, created_at) VALUES
                   ('{ws}', 'one', 'One', 0), ('{other_ws}', 'two', 'Two', 0);
                 INSERT INTO memberships (workspace_id, user_id, role, created_at) VALUES
                   ('{ws}', '{admin}', 'admin', 0), ('{ws}', '{member}', 'member', 0);
                 INSERT INTO projects (id, workspace_id, slug, name, created_at)
                   VALUES ('{project}', '{ws}', 'p', 'P', 0);
                 INSERT INTO workspace_disabled_features (workspace_id, feature) VALUES ('{ws}', 'forms');"
            ),
        )
        .await;
        let access = SqlAccess::new(db);
        assert_eq!(access.role_of(ws, admin).await.unwrap(), Some(Role::Admin), "admin");
        assert_eq!(access.role_of(ws, member).await.unwrap(), Some(Role::Member), "member");
        assert_eq!(access.role_of(ws, stranger).await.unwrap(), None, "stranger");
        assert_eq!(access.role_of(other_ws, admin).await.unwrap(), None, "other workspace");
        assert!(access.project_in_workspace(project, ws).await.unwrap(), "project");
        assert!(!access.project_in_workspace(project, other_ws).await.unwrap(), "foreign");
        assert!(!access.project_in_workspace(ProjectId::new(), ws).await.unwrap(), "unknown");
        assert!(!access.feature_enabled(ws, "forms").await.unwrap(), "off");
        assert!(access.feature_enabled(ws, "feeds").await.unwrap(), "other module on");
        assert!(access.feature_enabled(other_ws, "forms").await.unwrap(), "other workspace on");
    }
}
