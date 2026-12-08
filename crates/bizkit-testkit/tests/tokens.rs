//! API tokens: the admin operations, levels, and the session-only rule.

#[cfg(test)]
mod tokens {
    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use bizkit_core::ops::{Access, Level, Method, OpCtx, Operation, Role};
    use bizkit_core::validate::Validate;
    use bizkit_core::{ApiError, Module, ModuleContext};
    use bizkit_testkit::{SeededUser, SignedIn, TestApp};
    use http::StatusCode;
    use serde::{Deserialize, Serialize};
    use serde_json::json;
    use std::time::Duration;
    use utoipa::ToSchema;

    #[derive(Debug, Deserialize, ToSchema)]
    #[expect(dead_code, reason = "path params; the scope carries them")]
    #[serde(deny_unknown_fields)]
    struct ProbeInput {
        workspace_id: WorkspaceId,
        project_id: ProjectId,
    }

    impl Validate for ProbeInput {}

    #[derive(Debug, Serialize, ToSchema)]
    struct Probed {
        ok: bool,
    }

    struct Probe;

    impl Operation for Probe {
        type Input = ProbeInput;
        type Output = Probed;
        const ID: &'static str = "probe.write";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/probe";
        const ACCESS: Access = Access::Project(Level::Write);
        const SUMMARY: &'static str = "A write operation for tests";

        fn call(
            &self,
            _cx: OpCtx,
            _input: ProbeInput,
        ) -> impl Future<Output = Result<Probed, ApiError>> + Send {
            std::future::ready(Ok(Probed { ok: true }))
        }
    }

    #[derive(Debug)]
    struct ProbeModule;

    impl Module for ProbeModule {
        fn name(&self) -> &'static str {
            "probe"
        }

        fn describe(&self) -> &'static str {
            "A write operation for tests"
        }

        fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
            cx.op(Probe)
        }
    }

    struct Fixture {
        app: TestApp,
        workspace: WorkspaceId,
        project: ProjectId,
        admin: SignedIn,
        member: SignedIn,
        admin_user: SeededUser,
    }

    async fn fixture() -> Fixture {
        let app = TestApp::builder().module(ProbeModule).build().await;
        let admin_user = app.seed_user("admin@example.com").await;
        let member_user = app.seed_user("member@example.com").await;
        let workspace = app
            .seed_workspace("acme", &[(admin_user.id, Role::Admin), (member_user.id, Role::Member)])
            .await;
        let project = app.seed_project(workspace, "site").await;
        let admin = app.seed_session(admin_user.id).await;
        let member = app.seed_session(member_user.id).await;
        Fixture { app, workspace, project, admin, member, admin_user }
    }

    impl Fixture {
        fn tokens(&self) -> String {
            format!("/api/v1/workspaces/{}/tokens", self.workspace)
        }

        fn probe(&self) -> String {
            format!("/api/v1/workspaces/{}/projects/{}/probe", self.workspace, self.project)
        }

        async fn create(&self, level: &str, expires_in: &str) -> (String, String) {
            let body = json!({"name": "ci", "level": level, "expires_in": expires_in});
            let created = self.admin.client.post(&self.tokens(), &body).await;
            created.expect(StatusCode::CREATED);
            let secret = created["secret"].as_str().unwrap_or_default().to_owned();
            let id = created["token"]["id"].as_str().unwrap_or_default().to_owned();
            (id, secret)
        }
    }

    #[tokio::test]
    async fn an_admin_creates_lists_and_revokes_a_token() {
        let f = fixture().await;
        let body = json!({"name": "  deploy  ", "level": "write", "expires_in": "30d"});
        let created = f.admin.client.post(&f.tokens(), &body).await;
        created.expect(StatusCode::CREATED);
        let secret = created["secret"].as_str().unwrap_or_default();
        assert!(secret.starts_with("bk_") && secret.len() == 46, "secret shape: {secret}");
        assert_eq!(created["token"]["name"], "deploy", "name is trimmed");
        assert_eq!(created["token"]["level"], "write", "level");
        assert_eq!(created["token"]["display_prefix"], secret.get(..10).unwrap_or_default());
        assert_eq!(created["token"]["created_by"], f.admin_user.id.to_string(), "created_by");
        let span = sqlx::query_scalar::<_, i64>("SELECT expires_at - created_at FROM api_tokens")
            .fetch_one(f.app.platform().db().read())
            .await
            .unwrap_or(-1);
        assert_eq!(span, 30 * 24 * 60 * 60 * 1000, "30 days");
        assert!(created["token"]["expires_at"].is_string(), "expires_at is a timestamp");

        let list = f.admin.client.get(&f.tokens()).await;
        list.expect(StatusCode::OK);
        assert_eq!(list["items"].as_array().map(Vec::len), Some(1), "listed");
        assert!(!list.text.contains(secret), "the list never shows the secret");
        assert!(list["items"][0].get("secret").is_none());

        let id = created["token"]["id"].as_str().unwrap_or_default();
        f.admin.client.delete(&format!("{}/{id}", f.tokens())).await.expect(StatusCode::NO_CONTENT);
        assert_eq!(f.admin.client.get(&f.tokens()).await["items"], json!([]), "gone");
        let again = f.admin.client.delete(&format!("{}/{id}", f.tokens())).await;
        assert_eq!(again.status, StatusCode::NOT_FOUND, "revoking twice");
        let dead = f.app.with_token(secret).get(&format!("{}/self", f.tokens())).await;
        assert_eq!(dead.status, StatusCode::UNAUTHORIZED, "a revoked token stops at once");
    }

    #[tokio::test]
    async fn the_secret_is_stored_only_as_a_hash() {
        let f = fixture().await;
        let (_, secret) = f.create("read", "never").await;
        let rows = sqlx::query_as::<_, (String, Option<i64>)>(
            "SELECT secret_hash, expires_at FROM api_tokens",
        )
        .fetch_all(f.app.platform().db().read())
        .await
        .unwrap_or_default();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0.len(), 64, "SHA-256 hex");
        assert!(!rows[0].0.contains(&secret), "no plaintext");
        assert_eq!(rows[0].1, None, "never expires");
    }

    #[tokio::test]
    async fn expiry_choices_are_validated_and_enforced() {
        let f = fixture().await;
        for choice in ["1d", "7d", "30d", "90d", "365d", "never"] {
            f.create("read", choice).await;
        }
        let bad = f
            .admin
            .client
            .post(&f.tokens(), &json!({"name": "x", "level": "read", "expires_in": "2d"}))
            .await;
        assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", bad.text);
        let missing =
            f.admin.client.post(&f.tokens(), &json!({"name": "x", "level": "read"})).await;
        assert_eq!(missing.status, StatusCode::UNPROCESSABLE_ENTITY, "expires_in is required");
        let blank = f
            .admin
            .client
            .post(&f.tokens(), &json!({"name": " ", "level": "read", "expires_in": "1d"}))
            .await;
        assert_eq!(blank.status, StatusCode::UNPROCESSABLE_ENTITY, "name");

        let (_, day) = f.create("read", "1d").await;
        let client = f.app.with_token(&day);
        client.get(&format!("{}/self", f.tokens())).await.expect(StatusCode::OK);
        f.app.clock.advance(Duration::from_secs(24 * 60 * 60 + 1));
        let expired = client.get(&format!("{}/self", f.tokens())).await;
        assert_eq!(expired.status, StatusCode::UNAUTHORIZED, "after a day");
    }

    #[tokio::test]
    async fn a_member_cannot_manage_tokens() {
        let f = fixture().await;
        let body = json!({"name": "x", "level": "read", "expires_in": "1d"});
        assert_eq!(f.member.client.post(&f.tokens(), &body).await.status, StatusCode::FORBIDDEN);
        assert_eq!(f.member.client.get(&f.tokens()).await.status, StatusCode::FORBIDDEN);
        let anonymous = f.app.client().get(&f.tokens()).await;
        assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn tokens_of_another_workspace_are_out_of_reach() {
        let f = fixture().await;
        let (id, _) = f.create("read", "never").await;
        let other = f.app.seed_workspace("other", &[(f.admin_user.id, Role::Admin)]).await;
        let path = format!("/api/v1/workspaces/{other}/tokens/{id}");
        assert_eq!(f.admin.client.delete(&path).await.status, StatusCode::NOT_FOUND);
        assert_eq!(
            f.admin.client.get(&f.tokens()).await["items"].as_array().map(Vec::len),
            Some(1)
        );
    }

    #[tokio::test]
    async fn a_read_token_is_refused_on_a_write_operation() {
        let f = fixture().await;
        let (_, read) = f.create("read", "never").await;
        let (_, write) = f.create("write", "never").await;
        let denied = f.app.with_token(&read).post(&f.probe(), &json!({})).await;
        assert_eq!(denied.status, StatusCode::FORBIDDEN, "{}", denied.text);
        f.app.with_token(&write).post(&f.probe(), &json!({})).await.expect(StatusCode::OK);
        f.app.with_token(&read).get(&format!("{}/self", f.tokens())).await.expect(StatusCode::OK);
    }

    #[tokio::test]
    async fn a_token_is_refused_on_session_only_operations() {
        let f = fixture().await;
        let (_, write) = f.create("write", "never").await;
        let client = f.app.with_token(&write);
        assert_eq!(client.get("/api/v1/me").await.error_code(), Some("unauthenticated"));
        assert_eq!(client.get("/api/v1/me/sessions").await.status, StatusCode::UNAUTHORIZED);
        assert_eq!(
            client.post("/api/v1/auth/sign-out", &json!({})).await.status,
            StatusCode::UNAUTHORIZED
        );
        let body = json!({"name": "x", "level": "read", "expires_in": "1d"});
        assert_eq!(client.post(&f.tokens(), &body).await.status, StatusCode::FORBIDDEN, "no Admin");
        assert_eq!(client.get(&f.tokens()).await.status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn a_token_works_in_its_own_workspace_only() {
        let f = fixture().await;
        let (_, write) = f.create("write", "never").await;
        let other = f.app.seed_workspace("other", &[(f.admin_user.id, Role::Admin)]).await;
        let other_project = f.app.seed_project(other, "site").await;
        let path = format!("/api/v1/workspaces/{other}/projects/{other_project}/probe");
        let denied = f.app.with_token(&write).post(&path, &json!({})).await;
        assert_eq!(denied.status, StatusCode::NOT_FOUND, "another workspace is not found");
    }

    #[tokio::test]
    async fn tokens_self_names_the_caller() {
        let f = fixture().await;
        let (id, secret) = f.create("read", "never").await;
        let me = f.app.with_token(&secret).get(&format!("{}/self", f.tokens())).await;
        me.expect(StatusCode::OK);
        assert_eq!(me["id"], id.as_str(), "id");
        assert_eq!(me["name"], "ci", "name");
        assert_eq!(me["level"], "read", "level");
        assert_eq!(me["workspace_id"], f.workspace.to_string(), "workspace");
        let user = f.admin.client.get(&format!("{}/self", f.tokens())).await;
        assert_eq!(user.status, StatusCode::FORBIDDEN, "a session is not a token");
    }

    #[tokio::test]
    async fn a_bearer_that_does_not_resolve_is_anonymous_even_with_a_cookie() {
        let f = fixture().await;
        let client = f.admin.client.with_bearer("bk_nonsense");
        assert_eq!(client.get("/api/v1/me").await.status, StatusCode::UNAUTHORIZED);
        let (_, secret) = f.create("write", "never").await;
        let both = f.admin.client.with_bearer(&secret);
        assert_eq!(both.get("/api/v1/me").await.status, StatusCode::UNAUTHORIZED, "bearer wins");
    }

    #[tokio::test]
    async fn last_used_moves_at_most_hourly() {
        let f = fixture().await;
        let (_, secret) = f.create("read", "never").await;
        let client = f.app.with_token(&secret);
        let used = || async {
            sqlx::query_scalar::<_, Option<i64>>("SELECT last_used_at FROM api_tokens")
                .fetch_one(f.app.platform().db().read())
                .await
                .unwrap_or(None)
        };
        assert_eq!(used().await, None, "unused");
        client.get(&format!("{}/self", f.tokens())).await;
        let first = used().await;
        assert!(first.is_some(), "first use");
        f.app.clock.advance(Duration::from_mins(10));
        client.get(&format!("{}/self", f.tokens())).await;
        assert_eq!(used().await, first, "within the hour");
        f.app.clock.advance(Duration::from_hours(1));
        client.get(&format!("{}/self", f.tokens())).await;
        assert!(used().await > first, "after the hour");
    }

    async fn tool_names(app: &TestApp, secret: &str) -> Vec<String> {
        let listed = app.mcp(Some(secret)).list_tools().await;
        let tools = listed["tools"].as_array().cloned().unwrap_or_default();
        tools.iter().filter_map(|tool| tool["name"].as_str().map(str::to_owned)).collect()
    }

    #[tokio::test]
    async fn mcp_accepts_a_token_and_refuses_a_session() {
        let f = fixture().await;
        let (_, write) = f.create("write", "never").await;
        let (_, read) = f.create("read", "never").await;
        let names = tool_names(&f.app, &write).await;
        assert!(
            names.iter().any(|n| n == "tokens_self") && names.iter().any(|n| n == "probe_write"),
            "{names:?}"
        );
        let read_names = tool_names(&f.app, &read).await;
        assert!(!read_names.iter().any(|n| n == "probe_write"), "read token: {read_names:?}");
        assert!(!names.iter().any(|n| n == "tokens_create"), "tokens never reach Admin: {names:?}");

        let called = f.app.mcp(Some(&read)).call_tool("tokens_self", json!({})).await;
        assert_eq!(called["structuredContent"]["level"], "read", "{called}");

        let (anonymous, _) = f.app.mcp(None).call_tool_raw("tokens_self", json!({})).await;
        assert_eq!(anonymous, StatusCode::UNAUTHORIZED, "anonymous");
        let session_secret = &f.admin.cookie_value;
        let (status, _) =
            f.app.mcp(Some(session_secret)).call_tool_raw("tokens_self", json!({})).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "a session secret is not a token");
    }
}
