//! Invite links: create, preview, accept, and the ways a link stops working.

mod common;

#[cfg(test)]
mod invites {
    use std::time::Duration;

    use http::StatusCode;
    use serde_json::{Value, json};

    use crate::common::{Fixture, fixture};

    async fn create(f: &Fixture, body: &Value) -> (String, String) {
        let made = f.admin.client.post(&f.ws("/invites"), body).await;
        made.expect(StatusCode::CREATED);
        let url = made["url"].as_str().unwrap_or_default().to_owned();
        let token = url.rsplit('/').next().unwrap_or_default().to_owned();
        (made["invite"]["id"].as_str().unwrap_or_default().to_owned(), token)
    }

    #[tokio::test]
    async fn create_shows_the_url_once_and_stores_only_a_hash() {
        let f = fixture().await;
        let made = f.admin.client.post(&f.ws("/invites"), &json!({"role": "member"})).await;
        made.expect(StatusCode::CREATED);
        let url = made["url"].as_str().unwrap_or_default();
        assert!(url.starts_with("http://") && url.contains("/invite/"), "{url}");
        let token = url.rsplit('/').next().unwrap_or_default();
        assert_eq!(token.len(), 43, "32 bytes in base64url");
        assert_eq!(made["invite"]["max_uses"], 1, "default");
        assert_eq!(made["invite"]["uses"], 0);
        assert_eq!(made["invite"]["role"], "member");
        assert!(!made["invite"].to_string().contains(token), "the invite object has no token");

        let list = f.admin.client.get(&f.ws("/invites")).await;
        assert_eq!(list["items"].as_array().map(Vec::len), Some(1));
        assert!(!list.text.contains(token), "the list never shows the token");
        let rows = sqlx::query_as::<_, (String, i64, i64)>(
            "SELECT token_hash, expires_at - created_at, max_uses FROM invites",
        )
        .fetch_all(f.app.platform().db().read())
        .await
        .unwrap_or_default();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0.len(), 64, "SHA-256 hex");
        assert!(!rows[0].0.contains(token));
        assert_eq!(rows[0].1, 7 * 24 * 60 * 60 * 1000, "seven days");
    }

    #[tokio::test]
    async fn create_validates_and_needs_admin() {
        let f = fixture().await;
        for uses in [0, 51] {
            let bad = f
                .admin
                .client
                .post(&f.ws("/invites"), &json!({"role": "member", "max_uses": uses}))
                .await;
            assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY, "max_uses {uses}");
        }
        let top =
            f.admin.client.post(&f.ws("/invites"), &json!({"role": "admin", "max_uses": 50})).await;
        assert_eq!(top.status, StatusCode::CREATED, "50 uses and the admin role are fine");
        let bad_role = f.admin.client.post(&f.ws("/invites"), &json!({"role": "owner"})).await;
        assert_eq!(bad_role.status, StatusCode::UNPROCESSABLE_ENTITY);
        let body = json!({"role": "member"});
        assert_eq!(
            f.member.client.post(&f.ws("/invites"), &body).await.status,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            f.outsider.client.post(&f.ws("/invites"), &body).await.status,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            f.app.client().post(&f.ws("/invites"), &body).await.status,
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn preview_and_accept_add_a_member() {
        let f = fixture().await;
        let (_, token) = create(&f, &json!({"role": "member"})).await;
        let anon = f.app.client();
        let preview = anon.post("/api/v1/invites/preview", &json!({"token": token})).await;
        preview.expect(StatusCode::OK);
        assert_eq!(preview["workspace_name"], "acme");
        assert_eq!(preview["role"], "member");
        assert!(!preview.text.contains(&f.workspace.to_string()), "preview shows no IDs");

        let denied = anon.post("/api/v1/invites/accept", &json!({"token": token})).await;
        assert_eq!(denied.status, StatusCode::UNAUTHORIZED, "accept needs a user");
        let accepted =
            f.outsider.client.post("/api/v1/invites/accept", &json!({"token": token})).await;
        accepted.expect(StatusCode::OK);
        assert_eq!(accepted["workspace_id"], f.workspace.to_string());
        assert_eq!(accepted["already_member"], false);
        f.outsider.client.get(&f.ws("")).await.expect(StatusCode::OK);
        let members = f.admin.client.get(&f.ws("/members")).await;
        let emails: Vec<_> = members["items"]
            .as_array()
            .map_or_default(|items| items.iter().filter_map(|m| m["email"].as_str()).collect());
        for email in
            [f.admin_user.email.as_str(), f.member_user.email.as_str(), "outsider@example.com"]
        {
            assert!(emails.contains(&email), "{email} in {emails:?}");
        }
        let project = f.ws(&format!("/projects/{}", f.project));
        f.outsider.client.get(&project).await.expect(StatusCode::OK);
    }

    #[tokio::test]
    async fn a_single_use_link_is_used_up_and_accepting_twice_is_idempotent() {
        let f = fixture().await;
        let (_, token) = create(&f, &json!({"role": "member"})).await;
        let body = json!({"token": token});
        f.outsider.client.post("/api/v1/invites/accept", &body).await.expect(StatusCode::OK);
        let again = f.outsider.client.post("/api/v1/invites/accept", &body).await;
        again.expect(StatusCode::OK);
        assert_eq!(again["already_member"], true, "a member who accepts again is told so");
        let uses = sqlx::query_scalar::<_, i64>("SELECT uses FROM invites")
            .fetch_one(f.app.platform().db().read())
            .await
            .unwrap_or(-1);
        assert_eq!(uses, 1, "an idempotent accept uses nothing");

        let other = f.app.seed_user("other@example.com").await;
        let other = f.app.seed_session(other.id).await;
        let late = other.client.post("/api/v1/invites/accept", &body).await;
        assert_eq!(late.status, StatusCode::NOT_FOUND, "used up");
        let preview = f.app.client().post("/api/v1/invites/preview", &body).await;
        assert_eq!(preview.status, StatusCode::NOT_FOUND, "a used-up link has no preview");
    }

    #[tokio::test]
    async fn a_multi_use_link_stops_at_its_limit() {
        let f = fixture().await;
        let (_, token) = create(&f, &json!({"role": "admin", "max_uses": 2})).await;
        let body = json!({"token": token});
        for name in ["a", "b", "c"] {
            let user = f.app.seed_user(&format!("{name}@example.com")).await;
            let session = f.app.seed_session(user.id).await;
            let got = session.client.post("/api/v1/invites/accept", &body).await;
            let want = if name == "c" { StatusCode::NOT_FOUND } else { StatusCode::OK };
            assert_eq!(got.status, want, "{name}: {}", got.text);
        }
        let members = f.admin.client.get(&f.ws("/members")).await;
        let admins = members["items"]
            .as_array()
            .map_or(0, |items| items.iter().filter(|m| m["role"] == "admin").count());
        assert_eq!(admins, 3, "the invite's role applies");
    }

    #[tokio::test]
    async fn a_revoked_link_stops_working() {
        let f = fixture().await;
        let (id, token) = create(&f, &json!({"role": "member"})).await;
        let body = json!({"token": token});
        assert_eq!(
            f.member.client.delete(&f.ws(&format!("/invites/{id}"))).await.status,
            StatusCode::FORBIDDEN
        );
        f.admin
            .client
            .delete(&f.ws(&format!("/invites/{id}")))
            .await
            .expect(StatusCode::NO_CONTENT);
        f.admin
            .client
            .delete(&f.ws(&format!("/invites/{id}")))
            .await
            .expect(StatusCode::NO_CONTENT);
        let unknown = f
            .admin
            .client
            .delete(&f.ws(&format!("/invites/{}", bizkit_core::ids::InviteId::new())))
            .await;
        assert_eq!(
            unknown.status,
            StatusCode::NOT_FOUND,
            "an unknown invite; revoking twice is a no-op"
        );
        assert_eq!(
            f.app.client().post("/api/v1/invites/preview", &body).await.status,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            f.outsider.client.post("/api/v1/invites/accept", &body).await.status,
            StatusCode::NOT_FOUND
        );
        let list = f.admin.client.get(&f.ws("/invites")).await;
        assert_eq!(list["items"][0]["status"], "revoked", "the list keeps it, marked");
    }

    #[tokio::test]
    async fn an_expired_link_stops_working() {
        let f = fixture().await;
        let (_, token) = create(&f, &json!({"role": "member"})).await;
        let body = json!({"token": token});
        f.app.clock.advance(Duration::from_secs(7 * 24 * 60 * 60 - 1));
        f.app.client().post("/api/v1/invites/preview", &body).await.expect(StatusCode::OK);
        f.app.clock.advance(Duration::from_secs(2));
        assert_eq!(
            f.app.client().post("/api/v1/invites/preview", &body).await.status,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            f.outsider.client.post("/api/v1/invites/accept", &body).await.status,
            StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn unknown_and_malformed_tokens_are_404_or_422() {
        let f = fixture().await;
        let anon = f.app.client();
        let unknown = anon.post("/api/v1/invites/preview", &json!({"token": "x".repeat(43)})).await;
        assert_eq!(unknown.status, StatusCode::NOT_FOUND);
        let empty = anon.post("/api/v1/invites/preview", &json!({"token": ""})).await;
        assert_eq!(empty.status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn preview_and_accept_share_a_rate_limit() {
        let f = fixture().await;
        let anon = f.app.client();
        let body = json!({"token": "y".repeat(43)});
        for attempt in 0..10 {
            let got = anon.post("/api/v1/invites/preview", &body).await;
            assert_eq!(got.status, StatusCode::NOT_FOUND, "attempt {attempt}");
        }
        let limited = anon.post("/api/v1/invites/preview", &body).await;
        assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS, "{}", limited.text);
        let accept = f.outsider.client.post("/api/v1/invites/accept", &body).await;
        assert_eq!(accept.status, StatusCode::TOO_MANY_REQUESTS, "same client, same budget");
        f.app.clock.advance(Duration::from_secs(61));
        assert_eq!(anon.post("/api/v1/invites/preview", &body).await.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn the_seeded_team_has_an_open_invite() {
        let f = fixture().await;
        let team = f.app.seed_team("t1").await;
        let token = team.invite.url.rsplit('/').next().unwrap_or_default().to_owned();
        let preview =
            f.app.client().post("/api/v1/invites/preview", &json!({"token": token})).await;
        preview.expect(StatusCode::OK);
        assert_eq!(preview["workspace_name"], "Team t1");
        let admin = f.app.with_token(&team.write_token.secret);
        admin
            .get(&format!("/api/v1/workspaces/{}/tokens/self", team.workspace.id))
            .await
            .expect(StatusCode::OK);
    }
}
