//! Seed helpers: rows written straight into the database, so a test whose
//! subject is something else needs no sign-in flow.

#![expect(clippy::panic, reason = "test setup that fails should fail the test")]

use bizkit_core::auth::NewToken;
use bizkit_core::ids::{ProjectId, TokenId, UserId, WorkspaceId};
use bizkit_core::ops::{Role, TokenLevel};
use bizkit_core::time::UnixMillis;

use crate::test_app::TestApp;

/// A user row the helpers inserted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeededUser {
    /// The user.
    pub id: UserId,
    /// Their email.
    pub email: String,
}

/// An API token the helpers inserted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeededToken {
    /// The token row.
    pub id: TokenId,
    /// The secret to send as a bearer token.
    pub secret: String,
}

impl TestApp {
    /// Inserts a user whose `hd` is the domain of `email`.
    ///
    /// # Panics
    ///
    /// When the insert fails, such as for an email that is already taken.
    pub async fn seed_user(&self, email: &str) -> SeededUser {
        let id = UserId::new();
        let now = self.clock_now();
        let hd = email.rsplit_once('@').map_or(email, |(_, domain)| domain);
        let mut tx = self.write().await;
        sqlx::query(
            "INSERT INTO users (id, google_sub, email, name, hd, created_at, last_sign_in_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(bizkit_core::auth::fake_issuer::subject_for(email))
        .bind(email)
        .bind(email)
        .bind(hd)
        .bind(now)
        .bind(now)
        .execute(&mut *tx)
        .await
        .unwrap_or_else(|err| panic!("seeding user {email}: {err}"));
        tx.commit().await.unwrap_or_else(|err| panic!("{err:#}"));
        SeededUser { id, email: email.to_owned() }
    }

    /// Seeds the `team` persona under `ns`, as `bizkit dev seed` does.
    ///
    /// # Panics
    ///
    /// When `ns` is invalid or was seeded before.
    pub async fn seed_team(&self, ns: &str) -> bizkit_core::seed::TeamManifest {
        bizkit_core::seed::team(
            self.platform().db(),
            self.platform().config(),
            self.clock_now(),
            ns,
        )
        .await
        .unwrap_or_else(|err| panic!("seeding team {ns}: {err:#}"))
    }

    /// Seeds the `demo` persona under `ns`, as `bizkit dev seed --persona
    /// demo` does. Pass the modules in the app's order, scripts last.
    ///
    /// # Panics
    ///
    /// When `ns` is invalid or was seeded before, or a module's seed fails.
    pub async fn seed_demo(
        &self,
        ns: &str,
        modules: &[Box<dyn bizkit_core::Module>],
    ) -> bizkit_core::seed::DemoManifest {
        bizkit_core::seed::demo(
            self.platform().db(),
            self.platform().config(),
            self.clock_now(),
            ns,
            modules,
        )
        .await
        .unwrap_or_else(|err| panic!("seeding demo {ns}: {err:#}"))
    }

    /// Inserts a workspace and a membership for each of `members`.
    ///
    /// # Panics
    ///
    /// When an insert fails, such as for a slug that is already taken.
    pub async fn seed_workspace(&self, slug: &str, members: &[(UserId, Role)]) -> WorkspaceId {
        let id = WorkspaceId::new();
        let now = self.clock_now();
        let mut tx = self.write().await;
        sqlx::query("INSERT INTO workspaces (id, slug, name, created_at) VALUES (?, ?, ?, ?)")
            .bind(id)
            .bind(slug)
            .bind(slug)
            .bind(now)
            .execute(&mut *tx)
            .await
            .unwrap_or_else(|err| panic!("seeding workspace {slug}: {err}"));
        for (user_id, role) in members {
            sqlx::query(
                "INSERT INTO memberships (workspace_id, user_id, role, created_at)
                 VALUES (?, ?, ?, ?)",
            )
            .bind(id)
            .bind(user_id)
            .bind(role.as_str())
            .bind(now)
            .execute(&mut *tx)
            .await
            .unwrap_or_else(|err| panic!("seeding a membership in {slug}: {err}"));
        }
        tx.commit().await.unwrap_or_else(|err| panic!("{err:#}"));
        id
    }

    /// Inserts a project in `workspace_id`.
    ///
    /// # Panics
    ///
    /// When the insert fails, such as for a slug that is already taken there.
    pub async fn seed_project(&self, workspace_id: WorkspaceId, slug: &str) -> ProjectId {
        let id = ProjectId::new();
        let now = self.clock_now();
        let mut tx = self.write().await;
        sqlx::query(
            "INSERT INTO projects (id, workspace_id, slug, name, created_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(workspace_id)
        .bind(slug)
        .bind(slug)
        .bind(now)
        .execute(&mut *tx)
        .await
        .unwrap_or_else(|err| panic!("seeding project {slug}: {err}"));
        tx.commit().await.unwrap_or_else(|err| panic!("{err:#}"));
        id
    }

    /// Inserts an API token that never expires and returns its secret.
    ///
    /// # Panics
    ///
    /// When the insert fails, such as for an unknown workspace or user.
    pub async fn seed_token(
        &self,
        workspace_id: WorkspaceId,
        level: TokenLevel,
        created_by: UserId,
    ) -> SeededToken {
        let id = TokenId::new();
        let token = NewToken::generate();
        let now = self.clock_now();
        let mut tx = self.write().await;
        sqlx::query(
            "INSERT INTO api_tokens
               (id, workspace_id, name, display_prefix, secret_hash, level, created_by, created_at)
             VALUES (?, ?, 'seeded', ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(workspace_id)
        .bind(&token.display_prefix)
        .bind(&token.secret_hash)
        .bind(level.as_str())
        .bind(created_by)
        .bind(now)
        .execute(&mut *tx)
        .await
        .unwrap_or_else(|err| panic!("seeding a token: {err}"));
        tx.commit().await.unwrap_or_else(|err| panic!("{err:#}"));
        SeededToken { id, secret: token.secret }
    }

    /// Turns `feature` off in the workspace, as an admin would.
    ///
    /// # Panics
    ///
    /// When the insert fails.
    pub async fn seed_disabled_feature(&self, workspace_id: WorkspaceId, feature: &str) {
        let mut tx = self.write().await;
        sqlx::query(
            "INSERT OR IGNORE INTO workspace_disabled_features (workspace_id, feature)
             VALUES (?, ?)",
        )
        .bind(workspace_id)
        .bind(feature)
        .execute(&mut *tx)
        .await
        .unwrap_or_else(|err| panic!("turning {feature} off: {err}"));
        tx.commit().await.unwrap_or_else(|err| panic!("{err:#}"));
    }

    pub(crate) fn clock_now(&self) -> UnixMillis {
        self.platform().now()
    }

    pub(crate) async fn write(&self) -> bizkit_core::db::WriteTx {
        self.platform().db().write().await.unwrap_or_else(|err| panic!("{err:#}"))
    }
}
