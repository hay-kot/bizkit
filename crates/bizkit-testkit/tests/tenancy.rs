//! Workspaces, members, projects and features: who may call what.

mod common;

#[cfg(test)]
mod tenancy {
    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use http::StatusCode;
    use serde_json::{Value, json};

    use crate::common::fixture;

    #[tokio::test]
    async fn a_user_creates_a_workspace_and_becomes_its_admin() {
        let f = fixture().await;
        let created =
            f.outsider.client.post("/api/v1/workspaces", &json!({"name": "Acme Inc"})).await;
        created.expect(StatusCode::CREATED);
        assert_eq!(created["slug"], "acme-inc", "slug from the name");
        assert_eq!(created["role"], "admin", "creator role");
        let again =
            f.outsider.client.post("/api/v1/workspaces", &json!({"name": "Acme Inc"})).await;
        again.expect(StatusCode::CREATED);
        assert_eq!(again["slug"], "acme-inc-2", "a taken slug gets a suffix");
        let list = f.outsider.client.get("/api/v1/workspaces").await;
        assert_eq!(list["items"].as_array().map(Vec::len), Some(2), "the outsider's own");
        let theirs = f.member.client.get("/api/v1/workspaces").await;
        assert_eq!(theirs["items"].as_array().map(Vec::len), Some(1), "only the member's own");
        assert_eq!(theirs["items"][0]["slug"], "acme");
        assert_eq!(theirs["items"][0]["role"], "member");
        let blank = f.outsider.client.post("/api/v1/workspaces", &json!({"name": " "})).await;
        assert_eq!(blank.status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn access_matrix_for_workspace_operations() {
        let f = fixture().await;
        let anon = f.app.client();
        let missing = WorkspaceId::new();
        let ws = f.ws("");
        // (method, path, body, member status, admin status)
        let calls: Vec<(&str, String, Option<Value>, u16, u16)> = vec![
            ("GET", ws.clone(), None, 200, 200),
            ("PATCH", ws.clone(), Some(json!({"name": "Acme 2"})), 403, 200),
            ("GET", f.ws("/features"), None, 200, 200),
            ("PUT", f.ws("/features"), Some(json!({"features": []})), 403, 200),
            ("GET", f.ws("/members"), None, 200, 200),
            ("GET", f.ws("/invites"), None, 403, 200),
            ("POST", f.ws("/invites"), Some(json!({"role": "member"})), 403, 201),
            ("GET", f.ws("/projects"), None, 200, 200),
            ("POST", f.ws("/projects"), Some(json!({"name": "New"})), 201, 201),
            ("GET", f.ws("/tokens"), None, 403, 200),
        ];
        for (method, path, body, member, admin) in calls {
            let method: http::Method = method.parse().unwrap_or(http::Method::GET);
            let who = [
                ("anonymous", &anon, 401),
                ("outsider", &f.outsider.client, 404),
                ("member", &f.member.client, member),
                ("admin", &f.admin.client, admin),
            ];
            for (name, client, want) in who {
                let got = client.send(method.clone(), &path, body.as_ref()).await;
                assert_eq!(got.status.as_u16(), want, "{name} {method} {path}: {}", got.text);
            }
            let gone = f
                .admin
                .client
                .send(
                    method.clone(),
                    &path.replace(&f.workspace.to_string(), &missing.to_string()),
                    body.as_ref(),
                )
                .await;
            assert_eq!(gone.status, StatusCode::NOT_FOUND, "unknown workspace {method} {path}");
        }
    }

    #[tokio::test]
    async fn project_scope_matrix() {
        let f = fixture().await;
        let project = f.ws(&format!("/projects/{}", f.project));
        let other = f.ws(&format!("/projects/{}", ProjectId::new()));
        let anon = f.app.client();
        assert_eq!(anon.get(&project).await.status, StatusCode::UNAUTHORIZED);
        assert_eq!(f.outsider.client.get(&project).await.status, StatusCode::NOT_FOUND);
        assert_eq!(f.member.client.get(&project).await.status, StatusCode::OK);
        assert_eq!(
            f.admin.client.get(&other).await.status,
            StatusCode::NOT_FOUND,
            "unknown project"
        );
        let rename = json!({"name": "Renamed"});
        assert_eq!(f.outsider.client.patch(&project, &rename).await.status, StatusCode::NOT_FOUND);
        assert_eq!(f.member.client.patch(&project, &rename).await.status, StatusCode::OK, "write");
        assert_eq!(f.admin.client.patch(&project, &rename).await.status, StatusCode::OK);
        assert_eq!(f.member.client.delete(&project).await.status, StatusCode::FORBIDDEN);
        assert_eq!(f.outsider.client.delete(&project).await.status, StatusCode::NOT_FOUND);
        assert_eq!(f.admin.client.delete(&other).await.status, StatusCode::NOT_FOUND);
        f.admin.client.delete(&project).await.expect(StatusCode::NO_CONTENT);
        assert_eq!(f.admin.client.get(&project).await.status, StatusCode::NOT_FOUND, "deleted");
    }

    #[tokio::test]
    async fn projects_get_unique_slugs_and_reject_taken_ones() {
        let f = fixture().await;
        let path = f.ws("/projects");
        let made = f.admin.client.post(&path, &json!({"name": "Site"})).await;
        made.expect(StatusCode::CREATED);
        assert_eq!(made["slug"], "site-2", "the seeded project holds site");
        let taken = f.admin.client.post(&path, &json!({"name": "X", "slug": "site"})).await;
        assert_eq!(taken.status, StatusCode::CONFLICT, "{}", taken.text);
        let clash = f
            .admin
            .client
            .patch(
                &format!("{path}/{}", made["id"].as_str().unwrap_or_default()),
                &json!({"slug": "site"}),
            )
            .await;
        assert_eq!(clash.status, StatusCode::CONFLICT);
        let bad = f.admin.client.post(&path, &json!({"name": "X", "slug": "A B"})).await;
        assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
        let list = f.member.client.get(&path).await;
        assert_eq!(list["items"].as_array().map(Vec::len), Some(2));
    }

    #[tokio::test]
    async fn workspace_update_and_delete() {
        let f = fixture().await;
        let other = f.outsider.client.post("/api/v1/workspaces", &json!({"name": "Beta"})).await;
        let updated = f.admin.client.patch(&f.ws(""), &json!({"slug": "beta"})).await;
        assert_eq!(updated.status, StatusCode::CONFLICT, "slug taken by {}", other.text);
        let renamed =
            f.admin.client.patch(&f.ws(""), &json!({"name": "Acme Co", "slug": "acme-co"})).await;
        renamed.expect(StatusCode::OK);
        assert_eq!(renamed["slug"], "acme-co");
        assert_eq!(f.member.client.delete(&f.ws("")).await.status, StatusCode::FORBIDDEN);
        f.admin.client.delete(&f.ws("")).await.expect(StatusCode::NO_CONTENT);
        assert_eq!(f.admin.client.get(&f.ws("")).await.status, StatusCode::NOT_FOUND);
        let rows = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM projects")
            .fetch_one(f.app.platform().db().read())
            .await
            .unwrap_or(-1);
        assert_eq!(rows, 0, "projects go with the workspace");
    }

    #[tokio::test]
    async fn members_change_roles_and_a_workspace_keeps_an_admin() {
        let f = fixture().await;
        let list = f.member.client.get(&f.ws("/members")).await;
        assert_eq!(list["items"].as_array().map(Vec::len), Some(2));
        let admin_path = f.ws(&format!("/members/{}", f.admin_user.id));
        let member_path = f.ws(&format!("/members/{}", f.member_user.id));

        let demote = json!({"role": "member"});
        let sole_admin = f.admin.client.patch(&admin_path, &demote).await;
        assert_eq!(
            sole_admin.status,
            StatusCode::CONFLICT,
            "the last admin can't demote: {}",
            sole_admin.text
        );
        assert_eq!(f.admin.client.delete(&admin_path).await.status, StatusCode::CONFLICT);
        assert_eq!(
            f.admin.client.post(&f.ws("/leave"), &json!({})).await.status,
            StatusCode::CONFLICT
        );
        assert_eq!(
            f.member.client.patch(&member_path, &json!({"role": "admin"})).await.status,
            StatusCode::FORBIDDEN
        );
        assert_eq!(f.member.client.delete(&admin_path).await.status, StatusCode::FORBIDDEN);

        f.admin
            .client
            .patch(&member_path, &json!({"role": "admin"}))
            .await
            .expect(StatusCode::NO_CONTENT);
        f.admin.client.patch(&admin_path, &demote).await.expect(StatusCode::NO_CONTENT);
        assert_eq!(
            f.admin.client.get(&f.ws("/members")).await.status,
            StatusCode::OK,
            "still a member"
        );
        assert_eq!(
            f.admin.client.get(&f.ws("/tokens")).await.status,
            StatusCode::FORBIDDEN,
            "no longer admin"
        );
        let unknown = f
            .member
            .client
            .patch(&f.ws(&format!("/members/{}", bizkit_core::ids::UserId::new())), &demote)
            .await;
        assert_eq!(unknown.status, StatusCode::NOT_FOUND);

        f.member.client.delete(&admin_path).await.expect(StatusCode::NO_CONTENT);
        assert_eq!(f.admin.client.get(&f.ws("")).await.status, StatusCode::NOT_FOUND, "removed");
        let gone = f.member.client.delete(&admin_path).await;
        assert_eq!(gone.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn a_member_leaves() {
        let f = fixture().await;
        assert_eq!(
            f.outsider.client.post(&f.ws("/leave"), &json!({})).await.status,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            f.app.client().post(&f.ws("/leave"), &json!({})).await.status,
            StatusCode::UNAUTHORIZED
        );
        f.member.client.post(&f.ws("/leave"), &json!({})).await.expect(StatusCode::NO_CONTENT);
        assert_eq!(f.member.client.get(&f.ws("")).await.status, StatusCode::NOT_FOUND);
        let list = f.admin.client.get(&f.ws("/members")).await;
        assert_eq!(list["items"].as_array().map(Vec::len), Some(1));
    }

    #[tokio::test]
    async fn features_list_modules_and_refuse_unknown_names() {
        let f = fixture().await;
        let got = f.member.client.get(&f.ws("/features")).await;
        got.expect(StatusCode::OK);
        assert_eq!(got["items"], json!([]), "a bare app has no feature modules");
        let unknown = f
            .admin
            .client
            .put(&f.ws("/features"), &json!({"features": [{"name": "core", "enabled": false}]}))
            .await;
        assert_eq!(unknown.status, StatusCode::UNPROCESSABLE_ENTITY, "core is not a feature");
        assert!(unknown.text.contains("features.0.name"), "{}", unknown.text);
        let nothing = f
            .admin
            .client
            .put(&f.ws("/features"), &json!({"features": [{"name": "nope", "enabled": true}]}))
            .await;
        assert_eq!(nothing.status, StatusCode::UNPROCESSABLE_ENTITY);
    }
}
