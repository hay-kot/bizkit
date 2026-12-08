//! Sealed project secrets: the operations, the sealing and the module API.

mod common;

#[cfg(test)]
mod secrets {
    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use bizkit_core::ops::{Access, Level, Method, OpCtx, Operation};
    use bizkit_core::secrets::{SecretKey, Secrets};
    use bizkit_core::validate::Validate;
    use bizkit_core::{ApiError, Module, ModuleContext};
    use bizkit_testkit::{TEST_SECRETS_KEY, TestApp};
    use http::StatusCode;
    use serde::{Deserialize, Serialize};
    use serde_json::json;
    use utoipa::ToSchema;

    use crate::common::{Fixture, fixture};

    #[derive(Debug, Deserialize, ToSchema)]
    #[expect(dead_code, reason = "path params; the scope carries them")]
    #[serde(deny_unknown_fields)]
    struct RevealInput {
        workspace_id: WorkspaceId,
        project_id: ProjectId,
    }

    impl Validate for RevealInput {}

    #[derive(Debug, Serialize, ToSchema)]
    struct Revealed {
        token: Option<String>,
        names: Vec<String>,
    }

    struct Reveal;

    impl Operation for Reveal {
        type Input = RevealInput;
        type Output = Revealed;
        const ID: &'static str = "probe.reveal";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/probe";
        const ACCESS: Access = Access::Project(Level::Read);
        const SUMMARY: &'static str = "Reads secrets through the module API";

        async fn call(&self, cx: OpCtx, _input: RevealInput) -> Result<Revealed, ApiError> {
            let scope = cx.project_scope()?;
            let secrets = cx.platform().secrets();
            let token =
                secrets.get(scope, "API_TOKEN").await?.map(|value| value.expose().to_owned());
            let all = secrets.get_all(scope).await?;
            Ok(Revealed { token, names: all.into_keys().collect() })
        }
    }

    #[derive(Debug)]
    struct ProbeModule;

    impl Module for ProbeModule {
        fn name(&self) -> &'static str {
            "probe"
        }

        fn describe(&self) -> &'static str {
            "Reads secrets for tests"
        }

        fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
            cx.op(Reveal)
        }
    }

    impl Fixture {
        fn secrets_path(&self, tail: &str) -> String {
            format!("/api/v1/workspaces/{}/projects/{}/secrets{tail}", self.workspace, self.project)
        }
    }

    async fn sealed_rows(app: &TestApp) -> Vec<(String, Vec<u8>)> {
        sqlx::query_as::<_, (String, Vec<u8>)>(
            "SELECT name, sealed FROM project_secrets ORDER BY name, updated_at",
        )
        .fetch_all(app.platform().db().read())
        .await
        .unwrap_or_default()
    }

    #[tokio::test]
    async fn put_list_and_delete_never_show_values() {
        let f = fixture().await;
        let value = "s3cr3t-value-123";
        let put =
            f.member.client.put(&f.secrets_path("/API_TOKEN"), &json!({"value": value})).await;
        put.expect(StatusCode::OK);
        assert_eq!(put["name"], "API_TOKEN");
        assert!(!put.text.contains(value), "put response: {}", put.text);
        let list = f.member.client.get(&f.secrets_path("")).await;
        list.expect(StatusCode::OK);
        assert_eq!(list["items"][0]["name"], "API_TOKEN");
        assert!(!list.text.contains(value), "list response: {}", list.text);
        assert!(list["items"][0].get("value").is_none());

        let stored = sealed_rows(&f.app).await;
        assert_eq!(stored.len(), 1);
        assert!(!stored[0].1.windows(value.len()).any(|w| w == value.as_bytes()), "sealed");
        assert_eq!(stored[0].1.first(), Some(&1), "version byte");

        f.member.client.delete(&f.secrets_path("/API_TOKEN")).await.expect(StatusCode::NO_CONTENT);
        let gone = f.member.client.delete(&f.secrets_path("/API_TOKEN")).await;
        assert_eq!(gone.status, StatusCode::NOT_FOUND);
        assert_eq!(f.member.client.get(&f.secrets_path("")).await["items"], json!([]));
    }

    #[tokio::test]
    async fn every_put_seals_differently_and_replaces_the_value() {
        let f = fixture().await;
        let path = f.secrets_path("/API_TOKEN");
        f.admin.client.put(&path, &json!({"value": "same"})).await.expect(StatusCode::OK);
        let first = sealed_rows(&f.app).await;
        f.app.clock.advance(std::time::Duration::from_secs(5));
        let again = f.admin.client.put(&path, &json!({"value": "same"})).await;
        again.expect(StatusCode::OK);
        let second = sealed_rows(&f.app).await;
        assert_eq!(second.len(), 1, "one row per name");
        assert_ne!(first[0].1, second[0].1, "a fresh nonce for each put");
        let list = f.admin.client.get(&f.secrets_path("")).await;
        assert_ne!(
            list["items"][0]["created_at"], list["items"][0]["updated_at"],
            "created_at is kept, updated_at moves"
        );
    }

    #[tokio::test]
    async fn names_and_values_are_validated() {
        let f = fixture().await;
        for name in ["lower", "1ABC", "A-B", &"A".repeat(65)] {
            let got = f
                .admin
                .client
                .put(&f.secrets_path(&format!("/{name}")), &json!({"value": "x"}))
                .await;
            assert_eq!(got.status, StatusCode::UNPROCESSABLE_ENTITY, "name {name}");
        }
        let empty = f.admin.client.put(&f.secrets_path("/OK"), &json!({"value": ""})).await;
        assert_eq!(empty.status, StatusCode::UNPROCESSABLE_ENTITY, "empty value");
        let big =
            f.admin.client.put(&f.secrets_path("/OK"), &json!({"value": "x".repeat(4097)})).await;
        assert_eq!(big.status, StatusCode::UNPROCESSABLE_ENTITY, "4 KiB limit");
        let edge =
            f.admin.client.put(&f.secrets_path("/OK"), &json!({"value": "x".repeat(4096)})).await;
        assert_eq!(edge.status, StatusCode::OK, "4096 bytes fit");
        let long = f
            .admin
            .client
            .put(&f.secrets_path(&format!("/A{}", "B".repeat(63))), &json!({"value": "x"}))
            .await;
        assert_eq!(long.status, StatusCode::OK, "64 characters fit");
    }

    #[tokio::test]
    async fn access_matrix() {
        let f = fixture().await;
        let path = f.secrets_path("/API_TOKEN");
        let body = json!({"value": "v"});
        let anon = f.app.client();
        assert_eq!(anon.put(&path, &body).await.status, StatusCode::UNAUTHORIZED);
        assert_eq!(anon.get(&f.secrets_path("")).await.status, StatusCode::UNAUTHORIZED);
        assert_eq!(f.outsider.client.put(&path, &body).await.status, StatusCode::NOT_FOUND);
        assert_eq!(f.outsider.client.get(&f.secrets_path("")).await.status, StatusCode::NOT_FOUND);
        assert_eq!(f.outsider.client.delete(&path).await.status, StatusCode::NOT_FOUND);
        let wrong_project =
            format!("/api/v1/workspaces/{}/projects/{}/secrets", f.workspace, ProjectId::new());
        assert_eq!(f.admin.client.get(&wrong_project).await.status, StatusCode::NOT_FOUND);

        let read = f
            .app
            .seed_token(f.workspace, bizkit_core::ops::TokenLevel::Read, f.admin_user.id)
            .await;
        let reader = f.app.with_token(&read.secret);
        assert_eq!(
            reader.get(&f.secrets_path("")).await.status,
            StatusCode::OK,
            "read lists names"
        );
        assert_eq!(reader.put(&path, &body).await.status, StatusCode::FORBIDDEN, "read can't put");
        assert_eq!(reader.delete(&path).await.status, StatusCode::FORBIDDEN);
        let write = f
            .app
            .seed_token(f.workspace, bizkit_core::ops::TokenLevel::Write, f.member_user.id)
            .await;
        assert_eq!(f.app.with_token(&write.secret).put(&path, &body).await.status, StatusCode::OK);
    }

    #[tokio::test]
    async fn another_workspace_cannot_reach_a_project_by_id() {
        let f = fixture().await;
        f.admin
            .client
            .put(&f.secrets_path("/API_TOKEN"), &json!({"value": "v"}))
            .await
            .expect(StatusCode::OK);
        let theirs = f.outsider.client.post("/api/v1/workspaces", &json!({"name": "Theirs"})).await;
        let other = theirs["id"].as_str().unwrap_or_default();
        let crossed = format!("/api/v1/workspaces/{other}/projects/{}/secrets", f.project);
        assert_eq!(f.outsider.client.get(&crossed).await.status, StatusCode::NOT_FOUND);
        let put =
            f.outsider.client.put(&format!("{crossed}/API_TOKEN"), &json!({"value": "x"})).await;
        assert_eq!(put.status, StatusCode::NOT_FOUND, "the project is not in that workspace");
    }

    #[tokio::test]
    async fn modules_read_opened_values_through_the_platform() {
        let app = TestApp::builder().module(ProbeModule).build().await;
        let admin_user = app.seed_user("admin@example.com").await;
        let workspace =
            app.seed_workspace("acme", &[(admin_user.id, bizkit_core::ops::Role::Admin)]).await;
        let project = app.seed_project(workspace, "site").await;
        let admin = app.seed_session(admin_user.id).await;
        let base = format!("/api/v1/workspaces/{workspace}/projects/{project}");
        for (name, value) in [("API_TOKEN", "abc"), ("OTHER", "def")] {
            let put =
                admin.client.put(&format!("{base}/secrets/{name}"), &json!({"value": value})).await;
            put.expect(StatusCode::OK);
        }
        let got = admin.client.get(&format!("{base}/probe")).await;
        got.expect(StatusCode::OK);
        assert_eq!(got["token"], "abc");
        assert_eq!(got["names"], json!(["API_TOKEN", "OTHER"]));
    }

    #[tokio::test]
    async fn a_wrong_key_or_a_moved_row_does_not_open() {
        let app = TestApp::builder().module(ProbeModule).build().await;
        let admin_user = app.seed_user("admin@example.com").await;
        let workspace =
            app.seed_workspace("acme", &[(admin_user.id, bizkit_core::ops::Role::Admin)]).await;
        let project = app.seed_project(workspace, "site").await;
        let admin = app.seed_session(admin_user.id).await;
        let base = format!("/api/v1/workspaces/{workspace}/projects/{project}");
        admin
            .client
            .put(&format!("{base}/secrets/API_TOKEN"), &json!({"value": "abc"}))
            .await
            .expect(StatusCode::OK);
        let sealed = sealed_rows(&app).await.remove(0).1;
        let aad = format!("secret:{workspace}:{project}:API_TOKEN");

        let right = Secrets::new(
            &SecretKey::from_base64(TEST_SECRETS_KEY).unwrap_or_else(|e| panic!("{e}")),
        );
        assert_eq!(right.open(&sealed, aad.as_bytes()).ok().as_deref(), Some(b"abc".as_slice()));
        assert!(
            Secrets::new(&SecretKey::generate()).open(&sealed, aad.as_bytes()).is_err(),
            "other key"
        );
        assert!(right.open(&sealed, b"secret:x:y:API_TOKEN").is_err(), "other binding");

        let mut tx = app.platform().db().write().await.unwrap_or_else(|e| panic!("{e}"));
        sqlx::query("UPDATE project_secrets SET name = 'OTHER'")
            .execute(&mut *tx)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        tx.commit().await.unwrap_or_else(|e| panic!("{e}"));
        let moved = admin.client.get(&format!("{base}/probe")).await;
        assert_eq!(moved.status, StatusCode::INTERNAL_SERVER_ERROR, "a copied row doesn't open");
        assert!(!moved.text.contains("abc"), "{}", moved.text);
    }

    #[tokio::test]
    async fn secrets_go_with_their_project() {
        let f: Fixture = fixture().await;
        f.admin
            .client
            .put(&f.secrets_path("/API_TOKEN"), &json!({"value": "v"}))
            .await
            .expect(StatusCode::OK);
        f.admin
            .client
            .delete(&f.ws(&format!("/projects/{}", f.project)))
            .await
            .expect(StatusCode::NO_CONTENT);
        assert!(sealed_rows(&f.app).await.is_empty(), "deleted with the project");
    }
}
