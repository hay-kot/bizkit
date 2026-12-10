//! Google sign-in against the fake issuer, sessions, CSRF and sign-out.

#[cfg(test)]
mod sign_in {
    use std::time::Duration;

    use bizkit_testkit::{TestApp, location, path_of, session_cookie};
    use http::{Method, StatusCode, header};
    use serde_json::json;

    async fn error_of(app: &TestApp, callback: &str) -> String {
        let response = app.client().send_unchecked(Method::GET, callback, None).await;
        assert_eq!(response.status, StatusCode::FOUND, "{}", response.text);
        assert!(session_cookie(&response).is_none(), "a refusal sets no session");
        location(&response)
    }

    #[tokio::test]
    async fn the_whole_flow_signs_a_user_in() {
        let app = TestApp::new().await;
        let signed_in = app.sign_in("ada@example.com", Some("/w/acme?tab=1")).await;
        assert_eq!(signed_in.location, "/w/acme?tab=1", "back to next");
        assert_eq!(signed_in.cookie_name, "bizkit_session", "plain name on http");

        let me = signed_in.client.get("/api/v1/me").await;
        me.expect(StatusCode::OK);
        assert_eq!(me["email"], "ada@example.com", "email");
        assert_eq!(me["hd"], "example.com", "hd");
        assert_eq!(me["name"], "ada", "name");

        let again = app.sign_in("ada@example.com", None).await;
        assert_eq!(again.location, "/", "no next means home");
        let same = again.client.get("/api/v1/me").await;
        assert_eq!(same["id"], me["id"], "the same Google account is the same user");
    }

    #[tokio::test]
    async fn a_new_sign_in_refreshes_the_profile() {
        let app = TestApp::new().await;
        app.sign_in("ada@example.com", None).await;
        let mut tx = app.platform().db().write().await.unwrap_or_else(|_| unreachable!());
        sqlx::query("UPDATE users SET name = 'stale', hd = 'old.test'")
            .execute(&mut *tx)
            .await
            .unwrap_or_else(|_| unreachable!());
        tx.commit().await.unwrap_or_else(|_| unreachable!());
        let again = app.sign_in("ada@example.com", None).await;
        let me = again.client.get("/api/v1/me").await;
        assert_eq!(me["name"], "ada", "name follows Google");
        assert_eq!(me["hd"], "example.com", "hd follows Google");
    }

    #[tokio::test]
    async fn consumer_accounts_have_no_hd_and_are_refused() {
        let app = TestApp::new().await;
        for email in ["someone@gmail.com", "someone@googlemail.com"] {
            let callback = app.start_sign_in(email, None).await;
            assert_eq!(error_of(&app, &callback).await, "/sign-in?error=not_allowed", "{email}");
        }
    }

    #[tokio::test]
    async fn another_workspace_domain_is_refused() {
        let app = TestApp::new().await;
        let callback = app.start_sign_in("eve@other.org", None).await;
        assert_eq!(error_of(&app, &callback).await, "/sign-in?error=not_allowed");
        let users = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users")
            .fetch_one(app.platform().db().read())
            .await
            .unwrap_or(-1);
        assert_eq!(users, 0, "a refused account leaves no user");
    }

    #[tokio::test]
    async fn a_replayed_callback_is_expired() {
        let app = TestApp::new().await;
        let callback = app.start_sign_in("ada@example.com", None).await;
        let first = app.client().send_unchecked(Method::GET, &callback, None).await;
        assert!(session_cookie(&first).is_some(), "first use signs in");
        assert_eq!(error_of(&app, &callback).await, "/sign-in?error=expired", "replay");
    }

    #[tokio::test]
    async fn an_unknown_or_old_state_is_expired() {
        let app = TestApp::new().await;
        let callback = app.start_sign_in("ada@example.com", None).await;
        let forged = callback.replace("state=", "state=x");
        assert_eq!(error_of(&app, &forged).await, "/sign-in?error=expired", "forged state");
        assert_eq!(
            error_of(&app, "/auth/google/callback").await,
            "/sign-in?error=expired",
            "no state"
        );

        app.clock.advance(Duration::from_mins(11));
        assert_eq!(error_of(&app, &callback).await, "/sign-in?error=expired", "after 10 minutes");
    }

    #[tokio::test]
    async fn a_tampered_nonce_fails() {
        let app = TestApp::new().await;
        app.issuer().tamper_next_nonce();
        let callback = app.start_sign_in("ada@example.com", None).await;
        assert_eq!(error_of(&app, &callback).await, "/sign-in?error=failed");
        let ok = app.sign_in("ada@example.com", None).await;
        assert_eq!(ok.client.get("/api/v1/me").await.status, StatusCode::OK, "the switch is once");
    }

    #[tokio::test]
    async fn a_provider_error_fails() {
        let app = TestApp::new().await;
        let callback = app.start_sign_in("ada@example.com", None).await;
        let state = callback.split("state=").nth(1).unwrap_or_default();
        let denied = format!("/auth/google/callback?error=access_denied&state={state}");
        assert_eq!(error_of(&app, &denied).await, "/sign-in?error=failed");
    }

    #[tokio::test]
    async fn next_must_be_a_relative_path() {
        let app = TestApp::new().await;
        for (next, expected) in [
            ("//evil.test/x", "/"),
            ("https://evil.test/x", "/"),
            ("/\\evil.test", "/"),
            ("evil", "/"),
            ("/projects/1?a=b", "/projects/1?a=b"),
        ] {
            let signed_in = app.sign_in("ada@example.com", Some(next)).await;
            assert_eq!(signed_in.location, expected, "next {next:?}");
        }
    }

    #[tokio::test]
    async fn the_session_cookie_is_plain_on_http() {
        let app = TestApp::new().await;
        let callback = app.start_sign_in("ada@example.com", None).await;
        let response = app.client().send_unchecked(Method::GET, &callback, None).await;
        let cookie = set_cookie(&response);
        assert!(cookie.starts_with("bizkit_session="), "{cookie}");
        for attribute in ["HttpOnly", "SameSite=Lax", "Path=/", "Max-Age=2592000"] {
            assert!(cookie.contains(attribute), "{attribute} in {cookie}");
        }
        assert!(!cookie.contains("Secure"), "{cookie}");
        assert!(!cookie.contains("Domain"), "{cookie}");
    }

    #[tokio::test]
    async fn the_session_cookie_is_host_prefixed_and_secure_on_https() {
        let app = TestApp::builder()
            .config(|config| config.public_url = "https://localhost:8484".parse().ok())
            .build()
            .await;
        let callback = app.start_sign_in("ada@example.com", None).await;
        let response = app.client().send_unchecked(Method::GET, &callback, None).await;
        let cookie = set_cookie(&response);
        assert!(cookie.starts_with("__Host-bizkit_session="), "{cookie}");
        for attribute in ["HttpOnly", "SameSite=Lax", "Path=/", "Secure"] {
            assert!(cookie.contains(attribute), "{attribute} in {cookie}");
        }
        let signed_in = app.sign_in("ada@example.com", None).await;
        assert_eq!(signed_in.cookie_name, "__Host-bizkit_session");
        signed_in.client.get("/api/v1/me").await.expect(StatusCode::OK);
    }

    fn set_cookie(response: &bizkit_testkit::ApiResponse) -> String {
        response
            .headers
            .get(header::SET_COOKIE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned()
    }

    #[tokio::test]
    async fn without_google_config_start_sends_visitors_to_sign_in() {
        let app = TestApp::builder().config(|config| config.auth.google = None).build().await;
        let start = app.client().send_unchecked(Method::GET, "/auth/google/start", None).await;
        assert_eq!(start.status, StatusCode::FOUND);
        assert_eq!(location(&start), "/sign-in?error=unavailable");
        let callback =
            app.client().send_unchecked(Method::GET, "/auth/google/callback", None).await;
        assert_eq!(location(&callback), "/sign-in?error=unavailable");
        app.client().get("/api/v1/meta").await.expect(StatusCode::OK);
    }

    #[tokio::test]
    async fn the_authorize_page_without_a_hint_shows_a_form() {
        let app = TestApp::new().await;
        let start = app.client().send_unchecked(Method::GET, "/auth/google/start", None).await;
        let authorize = path_of(&location(&start));
        let page = app.client().send_unchecked(Method::GET, &authorize, None).await;
        assert_eq!(page.status, StatusCode::OK);
        assert!(page.text.contains("login_hint") && page.text.contains("Sign in"), "{}", page.text);
    }

    #[tokio::test]
    async fn sign_in_start_is_limited_per_client() {
        let app = TestApp::new().await;
        for _ in 0..20 {
            let response =
                app.client().send_unchecked(Method::GET, "/auth/google/start", None).await;
            assert_eq!(response.status, StatusCode::FOUND);
        }
        let limited = app.client().send_unchecked(Method::GET, "/auth/google/start", None).await;
        assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS, "{}", limited.text);
        app.clock.advance(Duration::from_secs(61));
        let later = app.client().send_unchecked(Method::GET, "/auth/google/start", None).await;
        assert_eq!(later.status, StatusCode::FOUND, "the window passes");
    }

    #[tokio::test]
    async fn a_rotated_provider_key_is_picked_up_after_a_minute() {
        let app = TestApp::new().await;
        app.sign_in("ada@example.com", None).await;
        let before = app.issuer().jwks_requests();
        app.issuer().rotate_key();
        let callback = app.start_sign_in("ada@example.com", None).await;
        assert_eq!(error_of(&app, &callback).await, "/sign-in?error=failed", "too soon to refetch");
        app.clock.advance(Duration::from_secs(61));
        let ok = app.sign_in("ada@example.com", None).await;
        ok.client.get("/api/v1/me").await.expect(StatusCode::OK);
        assert!(app.issuer().jwks_requests() > before, "the key set was fetched again");
    }

    #[tokio::test]
    async fn an_unknown_or_expired_cookie_is_anonymous() {
        let app = TestApp::new().await;
        let forged = app.client().with_session("bizkit_session", "nope");
        assert_eq!(forged.get("/api/v1/me").await.error_code(), Some("unauthenticated"));

        let signed_in = app.sign_in("ada@example.com", None).await;
        app.clock.advance(Duration::from_hours(31 * 24));
        let expired = signed_in.client.get("/api/v1/me").await;
        assert_eq!(expired.status, StatusCode::UNAUTHORIZED, "30 days without use");
    }

    #[tokio::test]
    async fn use_slides_the_session_up_to_ninety_days() {
        let app = TestApp::new().await;
        let signed_in = app.sign_in("ada@example.com", None).await;
        for _ in 0..8 {
            app.clock.advance(Duration::from_hours(20 * 24));
            let response = signed_in.client.get("/api/v1/me").await;
            if response.status == StatusCode::UNAUTHORIZED {
                break;
            }
            let renewed = session_cookie(&response);
            assert!(renewed.is_some(), "the slide re-issues the cookie");
        }
        let last = signed_in.client.get("/api/v1/me").await;
        assert_eq!(
            last.status,
            StatusCode::UNAUTHORIZED,
            "160 days in, the 90-day cap has ended it"
        );
    }

    #[tokio::test]
    async fn last_seen_moves_at_most_hourly() {
        let app = TestApp::new().await;
        let signed_in = app.sign_in("ada@example.com", None).await;
        let seen = || async {
            sqlx::query_scalar::<_, i64>("SELECT last_seen_at FROM sessions")
                .fetch_one(app.platform().db().read())
                .await
                .unwrap_or(-1)
        };
        let first = seen().await;
        app.clock.advance(Duration::from_mins(30));
        signed_in.client.get("/api/v1/me").await;
        assert_eq!(seen().await, first, "within the hour");
        app.clock.advance(Duration::from_mins(31));
        signed_in.client.get("/api/v1/me").await;
        assert!(seen().await > first, "after the hour");
    }

    #[tokio::test]
    async fn a_cross_site_write_with_the_cookie_is_refused() {
        let app = TestApp::new().await;
        let signed_in = app.sign_in("ada@example.com", None).await;
        let evil = signed_in.client.with_origin("https://evil.test");
        let refused = evil.post("/api/v1/auth/sign-out", &json!({})).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.text);
        signed_in.client.get("/api/v1/me").await.expect(StatusCode::OK);
        let read = evil.get("/api/v1/me").await;
        assert_eq!(read.status, StatusCode::OK, "reads pass");
    }

    #[tokio::test]
    async fn sign_out_ends_the_session_and_clears_the_cookie() {
        let app = TestApp::new().await;
        let signed_in = app.sign_in("ada@example.com", None).await;
        let out = signed_in.client.post("/api/v1/auth/sign-out", &json!({})).await;
        out.expect(StatusCode::NO_CONTENT);
        let cleared: Vec<_> = out
            .headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .collect();
        assert!(
            cleared.iter().any(|c| c.starts_with("bizkit_session=;") && c.contains("Max-Age=0")),
            "{cleared:?}"
        );
        let after = signed_in.client.get("/api/v1/me").await;
        assert_eq!(after.status, StatusCode::UNAUTHORIZED, "the cookie is dead");
    }

    #[tokio::test]
    async fn sessions_list_and_revoke() {
        let app = TestApp::new().await;
        let first = app.sign_in("ada@example.com", None).await;
        let second = app.sign_in("ada@example.com", None).await;
        let list = second.client.get("/api/v1/me/sessions").await;
        list.expect(StatusCode::OK);
        let items = list["items"].as_array().cloned().unwrap_or_default();
        assert_eq!(items.len(), 2, "two sessions");
        assert_eq!(items.iter().filter(|item| item["current"] == true).count(), 1, "one current");
        let other = items.iter().find(|item| item["current"] == false);
        let other_id = other.and_then(|item| item["id"].as_str()).unwrap_or_default();

        let path = format!("/api/v1/me/sessions/{other_id}");
        second.client.delete(&path).await.expect(StatusCode::NO_CONTENT);
        assert_eq!(
            first.client.get("/api/v1/me").await.status,
            StatusCode::UNAUTHORIZED,
            "revoked"
        );
        second.client.get("/api/v1/me").await.expect(StatusCode::OK);
        let gone = second.client.delete(&path).await;
        assert_eq!(gone.status, StatusCode::NOT_FOUND, "already gone");
    }

    #[tokio::test]
    async fn one_user_cannot_revoke_another_users_session() {
        let app = TestApp::new().await;
        let ada = app.sign_in("ada@example.com", None).await;
        let bob = app.sign_in("bob@example.com", None).await;
        let list = ada.client.get("/api/v1/me/sessions").await;
        let id = list["items"][0]["id"].as_str().unwrap_or_default().to_owned();
        let refused = bob.client.delete(&format!("/api/v1/me/sessions/{id}")).await;
        assert_eq!(refused.status, StatusCode::NOT_FOUND);
        ada.client.get("/api/v1/me").await.expect(StatusCode::OK);
    }

    async fn insert_user(app: &TestApp, id: &str, sub: Option<&str>, email: &str) {
        let mut tx = app.platform().db().write().await.unwrap_or_else(|_| unreachable!());
        sqlx::query(
            "INSERT INTO users (id, google_sub, email, name, created_at, last_sign_in_at)
             VALUES (?, ?, ?, ?, 0, 0)",
        )
        .bind(id)
        .bind(sub)
        .bind(email)
        .bind(email)
        .execute(&mut *tx)
        .await
        .unwrap_or_else(|_| unreachable!());
        tx.commit().await.unwrap_or_else(|_| unreachable!());
    }

    #[tokio::test]
    async fn google_attaches_to_a_user_without_a_google_account() {
        let app = TestApp::new().await;
        let id = "0190a5d0-0000-7000-8000-0000000000aa";
        insert_user(&app, id, None, "ada@example.com").await;
        let signed_in = app.sign_in("ada@example.com", None).await;
        let me = signed_in.client.get("/api/v1/me").await;
        assert_eq!(me["id"], id, "the same user");
        assert_eq!(me["hd"], "example.com", "hd comes from Google");
        let sub: Option<String> = sqlx::query_scalar("SELECT google_sub FROM users WHERE id = ?")
            .bind(id)
            .fetch_one(app.platform().db().read())
            .await
            .unwrap_or_else(|_| unreachable!());
        assert_eq!(
            sub.as_deref(),
            Some(bizkit_core::auth::fake_issuer::subject_for("ada@example.com").as_str()),
            "google_sub is attached"
        );
    }

    #[tokio::test]
    async fn google_refuses_an_email_held_by_another_google_account() {
        let app = TestApp::new().await;
        insert_user(
            &app,
            "0190a5d0-0000-7000-8000-0000000000ab",
            Some("someone-else"),
            "ada@example.com",
        )
        .await;
        let callback = app.start_sign_in("ada@example.com", None).await;
        assert_eq!(error_of(&app, &callback).await, "/sign-in?error=failed");
    }

    #[tokio::test]
    async fn a_google_rename_onto_a_taken_email_fails_without_a_500() {
        let app = TestApp::new().await;
        insert_user(&app, "0190a5d0-0000-7000-8000-0000000000ac", None, "ada2@example.com").await;
        // This user's Google account now reports ada2@, which the other user holds.
        let sub = bizkit_core::auth::fake_issuer::subject_for("ada2@example.com");
        insert_user(&app, "0190a5d0-0000-7000-8000-0000000000ad", Some(&sub), "old@example.com")
            .await;
        let callback = app.start_sign_in("ada2@example.com", None).await;
        assert_eq!(error_of(&app, &callback).await, "/sign-in?error=failed");
    }

    #[tokio::test]
    async fn the_periodic_sweep_deletes_expired_sessions_and_flows() {
        let app = TestApp::new().await;
        let sessions = || async {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM sessions")
                .fetch_one(app.platform().db().read())
                .await
                .unwrap_or(-1)
        };
        let flows = || async {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM auth_flows")
                .fetch_one(app.platform().db().read())
                .await
                .unwrap_or(-1)
        };
        app.sign_in("ada@example.com", None).await;
        app.start_sign_in("eve@example.com", None).await;
        app.clock.advance(Duration::from_hours(91 * 24));
        app.sign_in("bob@example.com", None).await;
        assert_eq!(sessions().await, 2, "sign-in does not sweep");
        assert_eq!(flows().await, 1, "eve's old attempt is still there");
        app.run_jobs().await;
        assert_eq!(sessions().await, 1, "only bob's");
        assert_eq!(flows().await, 0, "no old attempts");
    }
}
