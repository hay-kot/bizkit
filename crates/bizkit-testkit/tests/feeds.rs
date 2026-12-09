//! The feeds module: operations, the public ingest route and the alias.

#[cfg(test)]
mod feeds {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use bizkit_core::ops::{Role, TokenLevel};
    use bizkit_feeds::FeedsModule;
    use bizkit_testkit::{ApiResponse, SignedIn, TestApp};
    use ed25519_dalek::{Signer as _, SigningKey};
    use hmac::{Hmac, KeyInit as _, Mac as _};
    use http::{Method, StatusCode};
    use serde_json::{Value, json};
    use sha2::Sha256;

    const SECRET: &str = "It's a Secret to Everybody";

    struct Fixture {
        app: TestApp,
        workspace: WorkspaceId,
        project: ProjectId,
        admin: SignedIn,
        member: SignedIn,
        read_token: String,
        other_token: String,
    }

    async fn fixture() -> Fixture {
        let app = TestApp::builder().module(FeedsModule::new()).build().await;
        let admin_user = app.seed_user("admin@example.com").await;
        let member_user = app.seed_user("member@example.com").await;
        let other_user = app.seed_user("other@example.com").await;
        let workspace = app
            .seed_workspace("acme", &[(admin_user.id, Role::Admin), (member_user.id, Role::Member)])
            .await;
        let other_workspace = app.seed_workspace("other", &[(other_user.id, Role::Admin)]).await;
        let project = app.seed_project(workspace, "site").await;
        let admin = app.seed_session(admin_user.id).await;
        let member = app.seed_session(member_user.id).await;
        let read_token = app.seed_token(workspace, TokenLevel::Read, admin_user.id).await.secret;
        let other_token =
            app.seed_token(other_workspace, TokenLevel::Write, other_user.id).await.secret;
        Fixture { app, workspace, project, admin, member, read_token, other_token }
    }

    fn sign(secret: &str, body: &[u8]) -> String {
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(body);
        format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
    }

    impl Fixture {
        fn base(&self) -> String {
            format!("/api/v1/workspaces/{}/projects/{}/feeds", self.workspace, self.project)
        }

        async fn put_secret(&self, name: &str, value: &str) {
            let path = format!(
                "/api/v1/workspaces/{}/projects/{}/secrets/{name}",
                self.workspace, self.project
            );
            self.admin.client.put(&path, &json!({ "value": value })).await.expect(StatusCode::OK);
        }

        async fn create(&self, body: Value) -> Value {
            let created = self.admin.client.post(&self.base(), &body).await;
            created.expect(StatusCode::CREATED);
            created.body
        }

        /// A GitHub feed with one secret, `GH_SECRET`, set to [`SECRET`].
        async fn github_feed(&self) -> Value {
            self.put_secret("GH_SECRET", SECRET).await;
            self.create(json!({
                "name": "GitHub",
                "verifier": { "preset": "github", "secrets": ["GH_SECRET"] },
            }))
            .await
        }

        async fn deliver(
            &self,
            feed: &Value,
            headers: &[(&str, &str)],
            body: &[u8],
        ) -> ApiResponse {
            let key = feed["ingest_url"].as_str().unwrap().rsplit('/').next().unwrap().to_owned();
            self.app.client().send_raw(Method::POST, &format!("/in/{key}"), headers, body).await
        }

        /// A delivery signed the way GitHub does.
        async fn deliver_signed(&self, feed: &Value, delivery: &str, body: &str) -> ApiResponse {
            let signature = sign(SECRET, body.as_bytes());
            self.deliver(
                feed,
                &[
                    ("content-type", "application/json"),
                    ("x-github-event", "push"),
                    ("x-github-delivery", delivery),
                    ("x-hub-signature-256", &signature),
                ],
                body.as_bytes(),
            )
            .await
        }

        async fn events(&self, feed: &Value, query: &str) -> ApiResponse {
            let path = format!("{}/{}/events{query}", self.base(), feed["id"].as_str().unwrap());
            self.admin.client.get(&path).await
        }

        async fn stored(&self, feed: &Value) -> i64 {
            sqlx::query_scalar("SELECT count(*) FROM feed_events WHERE feed_id = ?")
                .bind(feed["id"].as_str().unwrap())
                .fetch_one(self.app.platform().db().read())
                .await
                .unwrap()
        }
    }

    #[tokio::test]
    async fn feeds_are_created_read_changed_and_deleted() {
        let f = fixture().await;
        let feed = f
            .create(json!({
                "name": " GitHub ",
                "verifier": { "preset": "github", "secrets": ["GH_SECRET"] },
            }))
            .await;
        assert_eq!(feed["name"], "GitHub");
        assert_eq!(feed["enabled"], true);
        assert_eq!(feed["max_body_bytes"], 1_048_576);
        assert_eq!(
            feed["verifier"],
            json!({
                "kind": "hmac_body",
                "header": "X-Hub-Signature-256",
                "algorithm": "sha256",
                "encoding": "hex",
                "prefix": "sha256=",
                "secrets": ["GH_SECRET"],
                "preset": "github",
            }),
            "the preset's expansion with its label"
        );
        assert_eq!(feed["event_id_from"], json!({ "header": "X-GitHub-Delivery" }));
        let url = feed["ingest_url"].as_str().unwrap();
        assert!(url.starts_with("http://localhost:8484/in/"), "{url}");
        assert!(feed.get("public_key").is_none(), "the key only shows inside the URL");
        let path = format!("{}/{}", f.base(), feed["id"].as_str().unwrap());

        let got = f.member.client.get(&path).await;
        got.expect(StatusCode::OK);
        assert_eq!(got.body, feed);
        let list = f.member.client.get(&f.base()).await;
        assert_eq!(list["items"].as_array().unwrap().len(), 1);

        let changed = f
            .member
            .client
            .patch(
                &path,
                &json!({
                    "name": "Renamed", "enabled": false, "max_body_bytes": 2048,
                    "verifier": { "kind": "none" },
                }),
            )
            .await;
        changed.expect(StatusCode::OK);
        assert_eq!(changed["name"], "Renamed");
        assert_eq!(changed["enabled"], false);
        assert_eq!(changed["max_body_bytes"], 2048);
        assert_eq!(changed["verifier"], json!({ "kind": "none" }));
        assert_eq!(changed["ingest_url"], feed["ingest_url"], "the key stays");
        assert_eq!(
            changed["event_id_from"], feed["event_id_from"],
            "a full config leaves the event id source alone"
        );

        f.member.client.delete(&path).await.expect(StatusCode::NO_CONTENT);
        f.member.client.get(&path).await.expect(StatusCode::NOT_FOUND);
        f.member.client.delete(&path).await.expect(StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn bad_feed_input_is_rejected_and_tokens_follow_their_level() {
        let f = fixture().await;
        let verifier = json!({ "preset": "github", "secrets": ["GH"] });
        for body in [
            json!({ "name": "", "verifier": verifier }),
            json!({ "name": "x", "verifier": { "preset": "gitlab", "secrets": ["GH"] } }),
            json!({ "name": "x", "verifier": { "preset": "github", "secrets": ["gh"] } }),
            json!({ "name": "x", "verifier": { "preset": "github", "secrets": [] } }),
            json!({ "name": "x", "verifier": verifier, "max_body_bytes": 8_388_609 }),
            json!({ "name": "x", "verifier": verifier, "max_body_bytes": 0 }),
            json!({ "name": "x", "verifier": verifier, "event_id_from": { "pointer": "id" } }),
            json!({ "name": "x" }),
        ] {
            f.admin.client.post(&f.base(), &body).await.expect(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let feed = f.github_feed().await;
        let read = f.app.with_token(&f.read_token);
        read.get(&f.base()).await.expect(StatusCode::OK);
        read.post(&f.base(), &json!({ "name": "x", "verifier": { "kind": "none" } }))
            .await
            .expect(StatusCode::FORBIDDEN);
        let path = format!("{}/{}", f.base(), feed["id"].as_str().unwrap());
        read.delete(&path).await.expect(StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn signed_deliveries_are_stored_in_order() {
        let f = fixture().await;
        let feed = f.github_feed().await;
        let first = r#"{"ref":"refs/heads/main","zen":"Keep it logically awesome."}"#;
        let reply = f.deliver_signed(&feed, "72d3162e-cc78-11e3-81ab-4c9367dc0958", first).await;
        reply.expect(StatusCode::OK);
        assert_eq!(reply.body, json!({ "ok": true }));
        f.deliver_signed(&feed, "73d3162e-cc78-11e3-81ab-4c9367dc0958", r#"{"n":2}"#)
            .await
            .expect(StatusCode::OK);

        let page = f.events(&feed, "?after=0").await;
        page.expect(StatusCode::OK);
        let items = page["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!((items[0]["seq"].as_i64(), items[1]["seq"].as_i64()), (Some(1), Some(2)));
        let event = &items[0];
        assert_eq!(event["body"], first, "raw body as text");
        assert_eq!(event["body_encoding"], "utf8");
        assert_eq!(event["method"], "POST");
        assert_eq!(event["origin"], "http");
        assert_eq!(event["content_type"], "application/json");
        assert_eq!(event["provider_event_id"], "72d3162e-cc78-11e3-81ab-4c9367dc0958");
        assert_eq!(event["verified_by"], "hmac_body:GH_SECRET");
        assert_eq!(event["headers"]["x-github-event"], "push");
        assert_eq!(
            event["headers"]["x-hub-signature-256"],
            sign(SECRET, first.as_bytes()),
            "the signature header stays so a consumer can verify again"
        );
        assert_eq!(page["next_cursor"], 2);
        assert_eq!(page["oldest_seq"], 1);
        assert_eq!(page["more"], false);
    }

    #[tokio::test]
    async fn a_bad_or_missing_signature_is_401_and_stores_nothing() {
        let f = fixture().await;
        let feed = f.github_feed().await;
        let body = br#"{"n":1}"#;
        let wrong = sign("another secret", body);
        for headers in [
            vec![("x-hub-signature-256", wrong.as_str()), ("x-github-delivery", "a")],
            vec![("x-github-delivery", "b")],
            vec![("x-hub-signature-256", "sha256=zz")],
        ] {
            let reply = f.deliver(&feed, &headers, body).await;
            reply.expect(StatusCode::UNAUTHORIZED);
            assert_eq!(reply.body, json!({ "ok": false }));
        }
        let tampered =
            f.deliver(&feed, &[("x-hub-signature-256", &sign(SECRET, body))], br#"{"n":2}"#).await;
        tampered.expect(StatusCode::UNAUTHORIZED);
        assert_eq!(f.stored(&feed).await, 0);
    }

    #[tokio::test]
    async fn a_secret_that_does_not_exist_yet_does_not_block_the_others() {
        let f = fixture().await;
        f.put_secret("OLD_SECRET", "retired").await;
        f.put_secret("NEW_SECRET", SECRET).await;
        let feed = f
            .create(json!({
                "name": "Rotating",
                "verifier": { "preset": "github", "secrets": ["OLD_SECRET", "MISSING", "NEW_SECRET"] },
            }))
            .await;
        f.deliver_signed(&feed, "d1", "{}").await.expect(StatusCode::OK);
        let old_signature = sign("retired", b"{}");
        f.deliver(
            &feed,
            &[("x-hub-signature-256", &old_signature), ("x-github-delivery", "d2")],
            b"{}",
        )
        .await
        .expect(StatusCode::OK);
        let events = f.events(&feed, "").await;
        assert_eq!(events["items"][0]["verified_by"], "hmac_body:NEW_SECRET");
        assert_eq!(events["items"][1]["verified_by"], "hmac_body:OLD_SECRET");
    }

    #[tokio::test]
    async fn a_repeated_delivery_id_answers_200_and_stores_once() {
        let f = fixture().await;
        let feed = f.github_feed().await;
        f.deliver_signed(&feed, "same", r#"{"a":1}"#).await.expect(StatusCode::OK);
        let again = f.deliver_signed(&feed, "same", r#"{"a":1}"#).await;
        again.expect(StatusCode::OK);
        assert_eq!(again.body, json!({ "ok": true }));
        f.deliver_signed(&feed, "other", r#"{"a":1}"#).await.expect(StatusCode::OK);
        assert_eq!(f.stored(&feed).await, 2);
        let seqs: Vec<i64> = f.events(&feed, "").await["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| event["seq"].as_i64().unwrap())
            .collect();
        assert_eq!(seqs, [1, 2], "the dropped repeat leaves no gap");
    }

    #[tokio::test]
    async fn a_body_over_the_limit_is_413() {
        let f = fixture().await;
        let feed = f
            .create(
                json!({ "name": "Small", "verifier": { "kind": "none" }, "max_body_bytes": 16 }),
            )
            .await;
        f.deliver(&feed, &[], &[b'x'; 16]).await.expect(StatusCode::OK);
        let reply = f.deliver(&feed, &[], &[b'x'; 17]).await;
        reply.expect(StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(f.stored(&feed).await, 1);
    }

    #[tokio::test]
    async fn only_post_is_accepted() {
        let f = fixture().await;
        let feed = f.github_feed().await;
        for method in [Method::GET, Method::PUT, Method::PATCH, Method::DELETE] {
            let key = feed["ingest_url"].as_str().unwrap().rsplit('/').next().unwrap().to_owned();
            let reply = f.app.client().send_raw(method, &format!("/in/{key}"), &[], b"").await;
            reply.expect(StatusCode::METHOD_NOT_ALLOWED);
        }
        assert_eq!(f.stored(&feed).await, 0);
    }

    #[tokio::test]
    async fn disabled_unknown_and_switched_off_feeds_answer_404() {
        let f = fixture().await;
        let feed = f.create(json!({ "name": "Open", "verifier": { "kind": "none" } })).await;
        f.deliver(&feed, &[], b"{}").await.expect(StatusCode::OK);

        let path = format!("{}/{}", f.base(), feed["id"].as_str().unwrap());
        f.admin.client.patch(&path, &json!({ "enabled": false })).await.expect(StatusCode::OK);
        f.deliver(&feed, &[], b"{}").await.expect(StatusCode::NOT_FOUND);
        f.events(&feed, "").await.expect(StatusCode::OK);
        f.admin.client.patch(&path, &json!({ "enabled": true })).await.expect(StatusCode::OK);
        f.deliver(&feed, &[], b"{}").await.expect(StatusCode::OK);

        let unknown = f.app.client().send_raw(Method::POST, "/in/nope", &[], b"{}").await;
        unknown.expect(StatusCode::NOT_FOUND);

        f.app.seed_disabled_feature(f.workspace, "feeds").await;
        f.deliver(&feed, &[], b"{}").await.expect(StatusCode::NOT_FOUND);
        f.admin.client.get(&f.base()).await.expect(StatusCode::FORBIDDEN);
        assert_eq!(f.stored(&feed).await, 2, "nothing stored while off");
    }

    #[tokio::test]
    async fn events_page_by_after_and_limit() {
        let f = fixture().await;
        let feed = f.create(json!({ "name": "Open", "verifier": { "kind": "none" } })).await;
        let empty = f.events(&feed, "?after=0").await;
        assert_eq!(empty["items"], json!([]));
        assert_eq!(empty["next_cursor"], 0);
        assert_eq!(empty["oldest_seq"], Value::Null);
        assert_eq!(empty["more"], false);
        for n in 1..=5 {
            f.deliver(&feed, &[], format!("event {n}").as_bytes()).await.expect(StatusCode::OK);
        }

        let first = f.events(&feed, "?after=0&limit=2").await;
        let bodies = |page: &ApiResponse| -> Vec<String> {
            page["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|event| event["body"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(bodies(&first), ["event 1", "event 2"]);
        assert_eq!((first["next_cursor"].as_i64(), first["more"].as_bool()), (Some(2), Some(true)));
        let second = f.events(&feed, "?after=2&limit=2").await;
        assert_eq!(bodies(&second), ["event 3", "event 4"]);
        assert_eq!(
            (second["next_cursor"].as_i64(), second["more"].as_bool()),
            (Some(4), Some(true))
        );
        let last = f.events(&feed, "?after=4&limit=2").await;
        assert_eq!(bodies(&last), ["event 5"]);
        assert_eq!((last["next_cursor"].as_i64(), last["more"].as_bool()), (Some(5), Some(false)));
        let past = f.events(&feed, "?after=5").await;
        assert_eq!(
            (past["next_cursor"].as_i64(), past["items"].as_array().map(Vec::len)),
            (Some(5), Some(0))
        );
        assert_eq!(past["oldest_seq"], 1);
        let everything = f.events(&feed, "").await;
        assert_eq!(everything["items"].as_array().unwrap().len(), 5, "after defaults to 0");

        for bad in ["?limit=0", "?limit=501", "?after=-1", "?after=x"] {
            f.events(&feed, bad).await.expect(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let unknown = format!("{}/{}/events", f.base(), uuid_like());
        f.admin.client.get(&unknown).await.expect(StatusCode::NOT_FOUND);
    }

    fn uuid_like() -> String {
        ProjectId::new().to_string()
    }

    #[tokio::test]
    async fn binary_bodies_come_back_as_base64() {
        let f = fixture().await;
        let feed = f.create(json!({ "name": "Open", "verifier": { "kind": "none" } })).await;
        f.deliver(&feed, &[], &[0xff, 0x00, 0xfe]).await.expect(StatusCode::OK);
        let event = f.events(&feed, "").await["items"][0].clone();
        assert_eq!(event["body"], "/wD+");
        assert_eq!(event["body_encoding"], "base64");
    }

    #[tokio::test]
    async fn credentials_and_the_query_string_are_handled_on_capture() {
        let f = fixture().await;
        let feed = f.create(json!({ "name": "Open", "verifier": { "kind": "none" } })).await;
        let key = feed["ingest_url"].as_str().unwrap().rsplit('/').next().unwrap().to_owned();
        f.app
            .client()
            .send_raw(
                Method::POST,
                &format!("/in/{key}?a=1&b=2"),
                &[
                    ("authorization", "Bearer secret"),
                    ("cookie", "session=abc"),
                    ("proxy-authorization", "Basic x"),
                    ("x-custom", "kept"),
                ],
                b"{}",
            )
            .await
            .expect(StatusCode::OK);
        let event = f.events(&feed, "").await["items"][0].clone();
        assert_eq!(event["query"], "a=1&b=2");
        let headers = event["headers"].as_object().unwrap();
        assert_eq!(headers["x-custom"], "kept");
        for dropped in ["authorization", "cookie", "proxy-authorization", "content-length"] {
            assert!(!headers.contains_key(dropped), "{dropped} is not stored");
        }
        assert_eq!(event["verified_by"], "none");
    }

    #[tokio::test]
    async fn the_alias_resolves_the_feed_and_checks_access_like_the_long_path() {
        let f = fixture().await;
        let feed = f.create(json!({ "name": "Open", "verifier": { "kind": "none" } })).await;
        f.deliver(&feed, &[], b"hello").await.expect(StatusCode::OK);
        let alias = format!("/api/v1/feeds/{}/events?after=0", feed["id"].as_str().unwrap());

        let read = f.app.with_token(&f.read_token);
        let page = read.get(&alias).await;
        page.expect(StatusCode::OK);
        assert_eq!(page["items"][0]["body"], "hello");
        assert_eq!(
            page.body,
            f.events(&feed, "?after=0").await.body,
            "same answer as the long path"
        );
        f.admin.client.get(&alias).await.expect(StatusCode::OK);

        let other = f.app.with_token(&f.other_token);
        let foreign = other.get(&alias).await;
        foreign.expect(StatusCode::NOT_FOUND);
        assert_eq!(foreign.error_code(), Some("not_found"));
        let anonymous = f.app.client().get(&alias).await;
        anonymous.expect(StatusCode::UNAUTHORIZED);

        let missing = format!("/api/v1/feeds/{}/events", uuid_like());
        read.get(&missing).await.expect(StatusCode::NOT_FOUND);
        read.get("/api/v1/feeds/not-an-id/events").await.expect(StatusCode::NOT_FOUND);
        f.app.client().get(&missing).await.expect(StatusCode::UNAUTHORIZED);
        read.get(&format!("{alias}&limit=0")).await.expect(StatusCode::UNPROCESSABLE_ENTITY);

        f.app.seed_disabled_feature(f.workspace, "feeds").await;
        read.get(&alias).await.expect(StatusCode::FORBIDDEN);
    }

    fn now_secs(f: &Fixture) -> i64 {
        f.app.platform().now().0 / 1000
    }

    fn hmac_sha256(key: &[u8], message: &[u8]) -> Vec<u8> {
        let mut mac = Hmac::<Sha256>::new_from_slice(key).unwrap();
        mac.update(message);
        mac.finalize().into_bytes().to_vec()
    }

    async fn test_verify(f: &Fixture, feed: &Value, request: Value) -> ApiResponse {
        let path = format!("{}/{}/test-verify", f.base(), feed["id"].as_str().unwrap());
        f.admin.client.post(&path, &request).await
    }

    #[tokio::test]
    async fn test_verify_runs_the_verifier_without_storing_anything() {
        let f = fixture().await;
        let feed = f.github_feed().await;
        let body = r#"{"n":1}"#;
        let signature = sign(SECRET, body.as_bytes());

        let ok = test_verify(
            &f,
            &feed,
            json!({ "headers": [["X-Hub-Signature-256", signature]], "body": body }),
        )
        .await;
        ok.expect(StatusCode::OK);
        assert_eq!(ok.body, json!({ "ok": true, "verified_by": "hmac_body:GH_SECRET" }));

        let as_object = test_verify(
            &f,
            &feed,
            json!({ "headers": { "x-hub-signature-256": signature }, "body_base64": "eyJuIjoxfQ==" }),
        )
        .await;
        assert_eq!(as_object["ok"], true, "headers as an object, body as base64");

        let bad = test_verify(
            &f,
            &feed,
            json!({ "headers": [["X-Hub-Signature-256", signature]], "body": "tampered" }),
        )
        .await;
        bad.expect(StatusCode::OK);
        assert_eq!(bad["ok"], false);
        assert!(bad["reason"].as_str().unwrap().contains("no listed secret"), "{}", bad.body);
        assert!(bad.body.get("verified_by").is_none());
        assert_eq!(f.stored(&feed).await, 0, "nothing stored");

        for request in [
            json!({ "headers": [["bad header", "x"]], "body": "" }),
            json!({ "headers": [], "body": "x", "body_base64": "eA==" }),
            json!({ "headers": [], "body_base64": "%%%" }),
            json!({ "body": "" }),
        ] {
            test_verify(&f, &feed, request).await.expect(StatusCode::UNPROCESSABLE_ENTITY);
        }
    }

    #[tokio::test]
    async fn test_verify_needs_write_access_and_a_feed_in_the_project() {
        let f = fixture().await;
        let feed = f.github_feed().await;
        let path = format!("{}/{}/test-verify", f.base(), feed["id"].as_str().unwrap());
        let request = json!({ "headers": [], "body": "" });
        f.app.with_token(&f.read_token).post(&path, &request).await.expect(StatusCode::FORBIDDEN);
        let missing = format!("{}/{}/test-verify", f.base(), uuid_like());
        f.admin.client.post(&missing, &request).await.expect(StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn stripe_deliveries_are_checked_for_signature_and_age() {
        let f = fixture().await;
        f.put_secret("STRIPE_OLD", "whsec_old").await;
        f.put_secret("STRIPE_NEW", "whsec_new").await;
        let feed = f
            .create(json!({
                "name": "Stripe",
                "verifier": { "preset": "stripe", "secrets": ["STRIPE_OLD", "STRIPE_NEW"] },
            }))
            .await;
        assert_eq!(feed["event_id_from"], json!({ "pointer": "/id" }));
        let stripe_header = |secret: &str, at: i64, body: &str| {
            let signed = format!("{at}.{body}");
            let digest = hex::encode(hmac_sha256(secret.as_bytes(), signed.as_bytes()));
            format!("t={at},v1={digest}")
        };
        let body = r#"{"id":"evt_1","type":"charge.succeeded"}"#;
        let now = now_secs(&f);

        for (secret, name) in [("whsec_new", "STRIPE_NEW"), ("whsec_old", "STRIPE_OLD")] {
            let body = body.replace("evt_1", name);
            let header = stripe_header(secret, now, &body);
            f.deliver(&feed, &[("stripe-signature", &header)], body.as_bytes())
                .await
                .expect(StatusCode::OK);
        }
        let page = f.events(&feed, "?after=0").await;
        assert_eq!(page["items"][0]["verified_by"], "hmac_template:STRIPE_NEW");
        assert_eq!(page["items"][1]["verified_by"], "hmac_template:STRIPE_OLD");
        assert_eq!(page["items"][1]["provider_event_id"], "STRIPE_OLD");

        let stale = stripe_header("whsec_new", now - 301, body);
        f.deliver(&feed, &[("stripe-signature", &stale)], body.as_bytes())
            .await
            .expect(StatusCode::UNAUTHORIZED);
        let other = stripe_header("whsec_other", now, body);
        f.deliver(&feed, &[("stripe-signature", &other)], body.as_bytes())
            .await
            .expect(StatusCode::UNAUTHORIZED);
        assert_eq!(f.stored(&feed).await, 2, "rejected deliveries are not stored");

        f.app.clock.advance(std::time::Duration::from_secs(400));
        let aged = stripe_header("whsec_new", now, body);
        let dry = test_verify(
            &f,
            &feed,
            json!({ "headers": { "Stripe-Signature": aged }, "body": body }),
        )
        .await;
        assert_eq!(dry["ok"], false, "test_verify reads the same clock");
        assert!(dry["reason"].as_str().unwrap().contains("tolerance"), "{}", dry.body);
    }

    #[tokio::test]
    async fn standard_webhooks_deliveries_verify_and_drop_repeats() {
        let f = fixture().await;
        let key = b"01234567890123456789012345678901";
        f.put_secret("SW", &format!("whsec_{}", STANDARD.encode(key))).await;
        let feed = f
            .create(json!({
                "name": "SW",
                "verifier": { "preset": "standard_webhooks", "secrets": ["SW"] },
            }))
            .await;
        let body = r#"{"type":"ping"}"#;
        let timestamp = now_secs(&f).to_string();
        let signed = format!("msg_1.{timestamp}.{body}");
        let signature = format!("v1,{}", STANDARD.encode(hmac_sha256(key, signed.as_bytes())));
        let headers = [
            ("webhook-id", "msg_1"),
            ("webhook-timestamp", timestamp.as_str()),
            ("webhook-signature", signature.as_str()),
        ];
        f.deliver(&feed, &headers, body.as_bytes()).await.expect(StatusCode::OK);
        f.deliver(&feed, &headers, body.as_bytes()).await.expect(StatusCode::OK);
        let page = f.events(&feed, "?after=0").await;
        assert_eq!(page["items"].as_array().unwrap().len(), 1, "same webhook-id stored once");
        assert_eq!(page["items"][0]["verified_by"], "hmac_template:SW");
        assert_eq!(page["items"][0]["provider_event_id"], "msg_1");

        let moved = [headers[0], ("webhook-timestamp", "1"), headers[2]];
        f.deliver(&feed, &moved, body.as_bytes()).await.expect(StatusCode::UNAUTHORIZED);
        f.deliver(&feed, &headers[1..], body.as_bytes()).await.expect(StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn discord_deliveries_are_checked_with_the_public_key() {
        let f = fixture().await;
        let key = SigningKey::from_bytes(&[11; 32]);
        f.put_secret("DISCORD_KEY", &hex::encode(key.verifying_key().to_bytes())).await;
        let feed = f
            .create(json!({
                "name": "Discord",
                "verifier": { "preset": "discord", "secrets": ["DISCORD_KEY"] },
            }))
            .await;
        assert_eq!(feed["event_id_from"], Value::Null);
        let body = br#"{"type":2,"data":{"name":"hello"}}"#;
        let timestamp = now_secs(&f).to_string();
        let signature =
            hex::encode(key.sign(&[timestamp.as_bytes(), body.as_slice()].concat()).to_bytes());
        let headers =
            [("x-signature-ed25519", signature.as_str()), ("x-signature-timestamp", &timestamp)];
        f.deliver(&feed, &headers, body).await.expect(StatusCode::OK);
        let page = f.events(&feed, "?after=0").await;
        assert_eq!(page["items"][0]["verified_by"], "ed25519:DISCORD_KEY");

        f.deliver(&feed, &headers, br#"{"type":1}"#).await.expect(StatusCode::UNAUTHORIZED);
        let other = SigningKey::from_bytes(&[12; 32]);
        let forged =
            hex::encode(other.sign(&[timestamp.as_bytes(), body.as_slice()].concat()).to_bytes());
        f.deliver(&feed, &[("x-signature-ed25519", &forged), headers[1]], body)
            .await
            .expect(StatusCode::UNAUTHORIZED);
        f.deliver(&feed, &headers[..1], body).await.expect(StatusCode::UNAUTHORIZED);
        assert_eq!(f.stored(&feed).await, 1);
    }

    #[tokio::test]
    async fn gitlab_token_deliveries_compare_the_header_with_the_secret() {
        let f = fixture().await;
        f.put_secret("GITLAB_TOKEN", "glpat-shared").await;
        let feed = f
            .create(json!({
                "name": "GitLab",
                "verifier": { "preset": "gitlab_token", "secrets": ["GITLAB_TOKEN"] },
            }))
            .await;
        let good = [("x-gitlab-token", "glpat-shared"), ("x-gitlab-event-uuid", "uuid-1")];
        f.deliver(&feed, &good, b"{}").await.expect(StatusCode::OK);
        f.deliver(&feed, &good, b"{}").await.expect(StatusCode::OK);
        let page = f.events(&feed, "?after=0").await;
        assert_eq!(page["items"].as_array().unwrap().len(), 1, "same event UUID stored once");
        assert_eq!(page["items"][0]["verified_by"], "static_token:GITLAB_TOKEN");
        f.deliver(&feed, &[("x-gitlab-token", "glpat-other")], b"{}")
            .await
            .expect(StatusCode::UNAUTHORIZED);
        f.deliver(&feed, &[], b"{}").await.expect(StatusCode::UNAUTHORIZED);
    }
}
