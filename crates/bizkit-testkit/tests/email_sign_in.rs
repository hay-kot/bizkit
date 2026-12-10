//! Email sign-in: keys by mail, policies, limits and linking with Google.

#[cfg(test)]
mod email_sign_in {
    use std::time::Duration;

    use bizkit_core::config::PolicyConfig;
    use bizkit_testkit::{TestApp, mail_key, session_cookie};
    use http::{Method, StatusCode, header};
    use serde_json::json;

    fn policy(name: &str, glob: &str, sign_up: bool) -> PolicyConfig {
        PolicyConfig { name: name.to_owned(), matches: vec![glob.to_owned()], sign_up }
    }

    async fn app() -> TestApp {
        TestApp::builder()
            .email_sign_in(vec![
                policy("team", "*@bizkit.test", true),
                policy("contractors", "*@nosignup.test", false),
            ])
            .build()
            .await
    }

    async fn count(app: &TestApp, sql: &'static str) -> i64 {
        sqlx::query_scalar::<_, i64>(sql).fetch_one(app.platform().db().read()).await.unwrap_or(-1)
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
    async fn an_allowed_glob_signs_up_by_link() {
        let app = app().await;
        let started = app.email_start("ada@bizkit.test", Some("/w/acme?tab=1")).await;
        started.response.expect(StatusCode::ACCEPTED);
        assert_eq!(started.response.body, json!({}), "empty body");
        let set_cookie = started
            .response
            .headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find(|c| c.starts_with("bizkit_email_sign_in="))
            .unwrap_or_default()
            .to_owned();
        for part in ["HttpOnly", "SameSite=Lax", "Path=/", "Max-Age=900"] {
            assert!(set_cookie.contains(part), "{part} in {set_cookie}");
        }

        let mail = app.newest_mail("ada@bizkit.test").await;
        assert_eq!(mail.subject, "Your bizkit sign-in key", "subject");
        assert!(mail.text.contains("http://localhost:8484/sign-in/email?token="), "link");
        assert!(mail.text.contains("15 minutes"), "ttl");
        let (token, _) = mail_key(&mail);

        let verified = app.email_verify_link(&token, started.cookie.as_ref()).await;
        verified.expect(StatusCode::OK);
        assert_eq!(verified["next"], "/w/acme?tab=1", "next");
        let cleared = verified
            .headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .any(|c| c.starts_with("bizkit_email_sign_in=;") && c.contains("Max-Age=0"));
        assert!(cleared, "the start cookie is cleared");
        let (name, value) = session_cookie(&verified).unwrap();
        let me = app.client().with_session(&name, &value).get("/api/v1/me").await;
        me.expect(StatusCode::OK);
        assert_eq!(me["email"], "ada@bizkit.test", "email");
        assert_eq!(me["name"], "ada@bizkit.test", "name is the address");
        assert!(me["hd"].is_null(), "no hd");
    }

    #[tokio::test]
    async fn a_typed_code_signs_in_whatever_its_case_or_dashes() {
        let app = app().await;
        app.email_start("ada@bizkit.test", None).await;
        let (_, code) = mail_key(&app.newest_mail("ada@bizkit.test").await);
        assert_eq!(code.len(), 9, "XXXX-XXXX");
        let typed = code.replace('-', "").to_lowercase();
        let verified = app.email_verify_code("  Ada@Bizkit.test ", &typed).await;
        verified.expect(StatusCode::OK);
        assert_eq!(verified["next"], "/", "default next");
        assert!(session_cookie(&verified).is_some(), "session");
    }

    #[tokio::test]
    async fn a_denied_address_gets_the_same_answer_and_no_mail() {
        let app = app().await;
        let started = app.email_start("eve@elsewhere.test", None).await;
        started.response.expect(StatusCode::ACCEPTED);
        assert!(started.cookie.is_some(), "same cookie as an allowed address");
        app.sign_in_work_done().await;
        assert!(app.mails("eve@elsewhere.test").is_empty(), "no mail");
        assert_eq!(count(&app, "SELECT COUNT(*) FROM email_sign_ins").await, 0, "no key");
    }

    #[tokio::test]
    async fn sign_up_false_mails_existing_users_only() {
        let app = app().await;
        app.email_start("new@nosignup.test", None).await.response.expect(StatusCode::ACCEPTED);
        app.sign_in_work_done().await;
        assert!(app.mails("new@nosignup.test").is_empty(), "no mail for a new address");

        insert_user(&app, "0190a5d0-0000-7000-8000-0000000000b1", None, "old@nosignup.test").await;
        let signed_in = app.email_sign_in("old@nosignup.test", None).await;
        let me = signed_in.client.get("/api/v1/me").await;
        assert_eq!(me["id"], "0190a5d0-0000-7000-8000-0000000000b1", "the existing user");
    }

    #[tokio::test]
    async fn a_new_address_is_checked_again_when_the_key_is_redeemed() {
        let app = app().await;
        let started = app.email_start("late@bizkit.test", None).await;
        let (token, _) = mail_key(&app.newest_mail("late@bizkit.test").await);
        let mut tx = app.platform().db().write().await.unwrap();
        sqlx::query("UPDATE email_sign_ins SET email = 'late@nosignup.test'")
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        let verified = app.email_verify_link(&token, started.cookie.as_ref()).await;
        assert_eq!(verified.status, StatusCode::UNAUTHORIZED, "policy no longer admits");
        assert_eq!(count(&app, "SELECT COUNT(*) FROM users").await, 0, "no user");
    }

    #[tokio::test]
    async fn mixed_case_input_lands_on_the_lowercase_account() {
        let app = app().await;
        let first = app.email_sign_in("Ada@BizKit.Test", None).await;
        let second = app.email_sign_in("ADA@bizkit.test", None).await;
        let one = first.client.get("/api/v1/me").await;
        let two = second.client.get("/api/v1/me").await;
        assert_eq!(one["email"], "ada@bizkit.test", "lowercase");
        assert_eq!(one["id"], two["id"], "one account");
        assert_eq!(count(&app, "SELECT COUNT(*) FROM users").await, 1, "one row");
    }

    #[tokio::test]
    async fn an_expired_key_is_refused() {
        let app = app().await;
        let started = app.email_start("ada@bizkit.test", None).await;
        let (token, code) = mail_key(&app.newest_mail("ada@bizkit.test").await);
        app.clock.advance(Duration::from_mins(16));
        let by_link = app.email_verify_link(&token, started.cookie.as_ref()).await;
        assert_eq!(by_link.status, StatusCode::UNAUTHORIZED, "link");
        assert_eq!(by_link.body, json!({"error": "expired"}), "body");
        let by_code = app.email_verify_code("ada@bizkit.test", &code).await;
        assert_eq!(by_code.status, StatusCode::UNAUTHORIZED, "code");
    }

    #[tokio::test]
    async fn a_key_works_once() {
        let app = app().await;
        let started = app.email_start("ada@bizkit.test", None).await;
        let (token, code) = mail_key(&app.newest_mail("ada@bizkit.test").await);
        app.email_verify_link(&token, started.cookie.as_ref()).await.expect(StatusCode::OK);
        let again = app.email_verify_link(&token, started.cookie.as_ref()).await;
        assert_eq!(again.status, StatusCode::UNAUTHORIZED, "reused link");
        let code_after_link = app.email_verify_code("ada@bizkit.test", &code).await;
        assert_eq!(code_after_link.status, StatusCode::UNAUTHORIZED, "the code died with the link");
    }

    #[tokio::test]
    async fn a_link_needs_its_browser_but_the_code_does_not() {
        let app = app().await;
        let started = app.email_start("ada@bizkit.test", None).await;
        let (token, code) = mail_key(&app.newest_mail("ada@bizkit.test").await);
        let without = app.email_verify_link(&token, None).await;
        assert_eq!(without.status, StatusCode::UNAUTHORIZED, "no cookie");
        let (name, _) = started.cookie.clone().unwrap();
        let other = (name, "someone-elses-secret".to_owned());
        let wrong = app.email_verify_link(&token, Some(&other)).await;
        assert_eq!(wrong.status, StatusCode::UNAUTHORIZED, "another browser's cookie");
        app.email_verify_code("ada@bizkit.test", &code).await.expect(StatusCode::OK);
    }

    #[tokio::test]
    async fn five_wrong_codes_stop_the_code_but_not_the_link() {
        let app = app().await;
        let started = app.email_start("ada@bizkit.test", None).await;
        let (token, code) = mail_key(&app.newest_mail("ada@bizkit.test").await);
        for attempt in 1..=5 {
            let wrong = app.email_verify_code("ada@bizkit.test", "AAAA-AAAA").await;
            assert_eq!(wrong.status, StatusCode::UNAUTHORIZED, "wrong {attempt}");
        }
        let right = app.email_verify_code("ada@bizkit.test", &code).await;
        assert_eq!(right.status, StatusCode::UNAUTHORIZED, "the sixth try is too late");
        assert_eq!(count(&app, "SELECT COUNT(*) FROM email_sign_ins").await, 1, "row stays");
        let link = app.email_verify_link(&token, started.cookie.as_ref()).await;
        link.expect(StatusCode::OK);
        assert!(session_cookie(&link).is_some(), "the link still signs in");
    }

    #[tokio::test]
    async fn a_second_start_in_the_same_browser_keeps_the_first_link_working() {
        let app = app().await;
        let first = app.email_start("ada@bizkit.test", None).await;
        let (name, value) = first.cookie.clone().unwrap();
        let (first_token, _) = mail_key(&app.newest_mail("ada@bizkit.test").await);
        let browser = app.client().with_session(&name, &value);
        let second = app.email_start_with(&browser, "ada@bizkit.test", None).await;
        second.response.expect(StatusCode::ACCEPTED);
        assert_eq!(second.cookie.as_ref(), first.cookie.as_ref(), "the browser secret is kept");
        app.email_verify_link(&first_token, second.cookie.as_ref()).await.expect(StatusCode::OK);
    }

    #[tokio::test]
    async fn a_malformed_start_cookie_is_replaced() {
        let app = app().await;
        let first = app.email_start("ada@bizkit.test", None).await;
        let (name, _) = first.cookie.unwrap();
        let browser = app.client().with_session(&name, "short");
        let second = app.email_start_with(&browser, "ada@bizkit.test", None).await;
        let (_, value) = second.cookie.unwrap();
        assert_eq!(value.len(), 43, "a fresh secret");
    }

    #[tokio::test]
    async fn verifying_a_key_for_b_replaces_the_session_of_a() {
        let app = app().await;
        let ada = app.email_sign_in("ada@bizkit.test", None).await;
        app.clock.advance(Duration::from_hours(2));
        let started = app.email_start("bob@bizkit.test", None).await;
        let (token, _) = mail_key(&app.newest_mail("bob@bizkit.test").await);
        let (email_name, email_value) = started.cookie.unwrap();
        let browser = ada.client.with_cookie(&email_name, &email_value);
        let verified = browser
            .send_unchecked(Method::POST, "/auth/email/verify", Some(&json!({ "token": token })))
            .await;
        verified.expect(StatusCode::OK);
        let sessions: Vec<_> = verified
            .headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .filter(|c| c.starts_with("bizkit_session="))
            .collect();
        assert_eq!(sessions.len(), 1, "one session cookie: {sessions:?}");
        let (name, value) = session_cookie(&verified).unwrap();
        let me = app.client().with_session(&name, &value).get("/api/v1/me").await;
        assert_eq!(me["email"], "bob@bizkit.test", "the browser is now bob");
    }

    #[tokio::test]
    async fn four_wrong_codes_leave_the_key_alive() {
        let app = app().await;
        app.email_start("ada@bizkit.test", None).await;
        let (_, code) = mail_key(&app.newest_mail("ada@bizkit.test").await);
        for _ in 0..4 {
            app.email_verify_code("ada@bizkit.test", "AAAA-AAAA").await;
        }
        app.email_verify_code("ada@bizkit.test", &code).await.expect(StatusCode::OK);
    }

    #[tokio::test]
    async fn the_sixth_start_in_fifteen_minutes_sends_no_mail() {
        let app = app().await;
        for n in 1..=6 {
            let started = app.email_start("ada@bizkit.test", None).await;
            assert_eq!(started.response.status, StatusCode::ACCEPTED, "start {n}");
        }
        app.sign_in_work_done().await;
        assert_eq!(app.mails("ada@bizkit.test").len(), 5, "five mails");
        app.clock.advance(Duration::from_mins(4));
        app.email_start("ada@bizkit.test", None).await;
        app.sign_in_work_done().await;
        assert_eq!(app.mails("ada@bizkit.test").len(), 6, "a token came back");
    }

    #[tokio::test]
    async fn the_per_client_limit_answers_429() {
        let app = app().await;
        for n in 0..10 {
            let started = app.email_start(&format!("p{n}@bizkit.test"), None).await;
            assert_eq!(started.response.status, StatusCode::ACCEPTED, "start {n}");
        }
        let limited = app.email_start("p10@bizkit.test", None).await;
        assert_eq!(limited.response.status, StatusCode::TOO_MANY_REQUESTS);
        assert!(limited.response.headers.contains_key(header::RETRY_AFTER), "Retry-After");
    }

    #[tokio::test]
    async fn bad_addresses_are_422_on_the_email_field() {
        let app = app().await;
        let long = format!("{}@bizkit.test", "a".repeat(243));
        assert_eq!(long.len(), 255);
        for bad in [long.as_str(), "nope", "a@b", ""] {
            let started = app.email_start(bad, None).await;
            assert_eq!(started.response.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
            assert_eq!(started.response.error_code(), Some("validation"), "{bad}");
            assert!(started.response.body.pointer("/error/fields/email").is_some(), "{bad}");
            assert!(started.cookie.is_none(), "no cookie for {bad}");
        }
    }

    #[tokio::test]
    async fn verify_wants_a_token_or_an_email_with_a_code() {
        let app = app().await;
        let client = app.client();
        for body in [
            json!({}),
            json!({"token": "x", "code": "ABCD-EFGH"}),
            json!({"token": "x", "email": "a@bizkit.test", "code": "ABCD-EFGH"}),
            json!({"email": "a@bizkit.test"}),
        ] {
            let response =
                client.send_unchecked(Method::POST, "/auth/email/verify", Some(&body)).await;
            assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        }
    }

    #[tokio::test]
    async fn big_bodies_are_refused() {
        let app = app().await;
        let big = vec![b'a'; 5000];
        let response = app
            .client()
            .send_raw(
                Method::POST,
                "/auth/email/start",
                &[("host", "localhost:8484"), ("content-type", "application/json")],
                &big,
            )
            .await;
        assert_eq!(response.status, StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn email_sign_in_that_is_off_answers_404() {
        let app = TestApp::new().await;
        let started = app.email_start("ada@bizkit.test", None).await;
        assert_eq!(started.response.status, StatusCode::NOT_FOUND);
        assert_eq!(started.response.body, json!({"error": "unavailable"}));
        let verify = app.email_verify_code("ada@bizkit.test", "ABCD-EFGH").await;
        assert_eq!(verify.status, StatusCode::NOT_FOUND, "verify too");
    }

    #[tokio::test]
    async fn meta_reports_the_sign_in_methods() {
        let both = app().await;
        let both_meta = both.client().get("/api/v1/meta").await;
        assert_eq!(both_meta["sign_in"], json!({"google": true, "email": true}));
        let google_only = TestApp::new().await;
        let google_meta = google_only.client().get("/api/v1/meta").await;
        assert_eq!(google_meta["sign_in"], json!({"google": true, "email": false}));
        let email_only = TestApp::builder()
            .config(|config| config.auth.google = None)
            .email_sign_in(vec![])
            .build()
            .await;
        let email_meta = email_only.client().get("/api/v1/meta").await;
        assert_eq!(email_meta["sign_in"], json!({"google": false, "email": true}));
    }

    #[tokio::test]
    async fn a_google_user_signing_in_by_email_keeps_the_same_id() {
        let app = TestApp::builder()
            .email_sign_in(vec![policy("team", "*@bizkit.test", true)])
            .build()
            .await;
        let google = app.sign_in("ada@example.com", None).await;
        let id = google.client.get("/api/v1/me").await["id"].clone();
        // `example.com` matches no policy: an existing user still gets a key.
        let by_email = app.email_sign_in("ada@example.com", None).await;
        let me = by_email.client.get("/api/v1/me").await;
        assert_eq!(me["id"], id, "same user");
        assert_eq!(me["hd"], "example.com", "Google profile untouched");
        assert_eq!(count(&app, "SELECT COUNT(*) FROM users").await, 1, "one row");
    }

    #[tokio::test]
    async fn an_email_user_who_signs_in_with_google_keeps_the_id() {
        let app = TestApp::builder()
            .email_sign_in(vec![policy("example", "*@example.com", true)])
            .build()
            .await;
        let by_email = app.email_sign_in("ada@example.com", None).await;
        let id = by_email.client.get("/api/v1/me").await["id"].clone();
        let google = app.sign_in("ada@example.com", None).await;
        let me = google.client.get("/api/v1/me").await;
        assert_eq!(me["id"], id, "same user");
        assert_eq!(me["hd"], "example.com", "hd now set");
        let sub: Option<String> = sqlx::query_scalar("SELECT google_sub FROM users")
            .fetch_one(app.platform().db().read())
            .await
            .unwrap_or_default();
        assert!(sub.is_some(), "google_sub attached");
    }

    #[tokio::test]
    async fn the_periodic_sweep_deletes_expired_keys() {
        let app = app().await;
        app.email_start("ada@bizkit.test", None).await;
        app.sign_in_work_done().await;
        assert_eq!(count(&app, "SELECT COUNT(*) FROM email_sign_ins").await, 1, "one key");
        app.clock.advance(Duration::from_mins(20));
        app.email_start("bob@bizkit.test", None).await;
        app.sign_in_work_done().await;
        assert_eq!(count(&app, "SELECT COUNT(*) FROM email_sign_ins").await, 2, "no sweep yet");
        app.run_jobs().await;
        assert_eq!(count(&app, "SELECT COUNT(*) FROM email_sign_ins").await, 1, "only bob's");
    }
}
