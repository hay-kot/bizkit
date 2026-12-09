//! Feeds with scripts: the `script` verifier, rejections, `feeds.event_received`,
//! the ingest rate limit, key rotation and the Discord handshake.

#[cfg(test)]
mod feeds_hooks {
    use std::sync::Arc;
    use std::time::Duration;

    use bizkit_core::egress::{HttpClient, RecordingHttp};
    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use bizkit_core::ops::Role;
    use bizkit_feeds::FeedsModule;
    use bizkit_scripts::ScriptsModule;
    use bizkit_testkit::{ApiResponse, SignedIn, TestApp};
    use ed25519_dalek::{Signer as _, SigningKey};
    use http::{Method, StatusCode};
    use serde_json::{Value, json};

    struct Fixture {
        app: TestApp,
        http: Arc<RecordingHttp>,
        workspace: WorkspaceId,
        project: ProjectId,
        admin: SignedIn,
        member: SignedIn,
    }

    async fn fixture() -> Fixture {
        let http = Arc::new(RecordingHttp::new());
        let shared_http: Arc<dyn HttpClient> = Arc::<RecordingHttp>::clone(&http);
        let app = TestApp::builder()
            .module(FeedsModule::new())
            .module(ScriptsModule::new())
            .http(shared_http)
            .build()
            .await;
        let admin_user = app.seed_user("admin@example.com").await;
        let member_user = app.seed_user("member@example.com").await;
        let workspace = app
            .seed_workspace("acme", &[(admin_user.id, Role::Admin), (member_user.id, Role::Member)])
            .await;
        let project = app.seed_project(workspace, "site").await;
        let admin = app.seed_session(admin_user.id).await;
        let member = app.seed_session(member_user.id).await;
        Fixture { app, http, workspace, project, admin, member }
    }

    fn key_of(feed: &Value) -> String {
        feed["ingest_url"].as_str().unwrap().rsplit('/').next().unwrap().to_owned()
    }

    impl Fixture {
        fn project_path(&self, tail: &str) -> String {
            format!("/api/v1/workspaces/{}/projects/{}/{tail}", self.workspace, self.project)
        }

        async fn put_secret(&self, name: &str, value: &str) {
            self.admin
                .client
                .put(&self.project_path(&format!("secrets/{name}")), &json!({ "value": value }))
                .await
                .expect(StatusCode::OK);
        }

        async fn create(&self, body: Value) -> Value {
            let created = self.admin.client.post(&self.project_path("feeds"), &body).await;
            created.expect(StatusCode::CREATED);
            created.body
        }

        async fn open_feed(&self) -> Value {
            self.create(json!({ "name": "Open", "verifier": { "kind": "none" } })).await
        }

        async fn script_feed(&self, name: &str) -> Value {
            self.create(json!({ "name": name, "verifier": { "kind": "script" } })).await
        }

        async fn script(&self, hook: &str, feed: &Value, source: &str) -> Value {
            let created = self
                .admin
                .client
                .post(
                    &self.project_path("scripts"),
                    &json!({ "hook": hook, "name": "s", "source": source, "target_kind": "feeds.feed", "target_id": feed["id"] }),
                )
                .await;
            created.expect(StatusCode::CREATED);
            created.body
        }

        async fn deliver(&self, feed: &Value, headers: &[(&str, &str)], body: &str) -> ApiResponse {
            self.app
                .client()
                .send_raw(Method::POST, &format!("/in/{}", key_of(feed)), headers, body.as_bytes())
                .await
        }

        async fn rejections(&self, feed: &Value) -> Vec<Value> {
            let path =
                self.project_path(&format!("feeds/{}/rejections", feed["id"].as_str().unwrap()));
            let got = self.member.client.get(&path).await;
            got.expect(StatusCode::OK);
            got["items"].as_array().unwrap().clone()
        }

        async fn stored(&self, feed: &Value) -> i64 {
            sqlx::query_scalar("SELECT count(*) FROM feed_events WHERE feed_id = ?")
                .bind(feed["id"].as_str().unwrap())
                .fetch_one(self.app.platform().db().read())
                .await
                .unwrap()
        }

        /// Sync runs are recorded by a background task; wait for `count` rows.
        async fn wait_for_runs(&self, script: &Value, count: usize) -> Vec<Value> {
            let path =
                self.project_path(&format!("scripts/{}/runs", script["id"].as_str().unwrap()));
            for _ in 0..200 {
                let got = self.admin.client.get(&path).await;
                let runs = got["items"].as_array().unwrap().clone();
                if runs.len() >= count {
                    return runs;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("the run records never reached {count}");
        }

        async fn run(&self, script: &Value, run: &Value) -> Value {
            let path = self.project_path(&format!(
                "scripts/{}/runs/{}",
                script["id"].as_str().unwrap(),
                run["id"].as_str().unwrap()
            ));
            self.admin.client.get(&path).await.body
        }
    }

    #[tokio::test]
    async fn rejections_keep_the_newest_fifty_with_filtered_headers_and_no_body() {
        let f = fixture().await;
        f.put_secret("TOKEN", "right").await;
        let feed = f
            .create(json!({
                "name": "Token",
                "verifier": { "kind": "static_token", "header": "x-token", "secrets": ["TOKEN"] },
            }))
            .await;
        for n in 0..55 {
            let reply = f
                .deliver(
                    &feed,
                    &[("x-token", "wrong"), ("x-n", &n.to_string()), ("authorization", "Bearer s")],
                    "private body",
                )
                .await;
            reply.expect(StatusCode::UNAUTHORIZED);
        }
        let items = f.rejections(&feed).await;
        assert_eq!(items.len(), 50, "older rows are pruned");
        assert_eq!(items[0]["headers"]["x-n"], "54", "newest first");
        assert_eq!(items[49]["headers"]["x-n"], "5");
        assert_eq!(items[0]["headers"]["x-token"], "wrong", "values as captured");
        assert!(items[0]["headers"].get("authorization").is_none(), "credentials are not kept");
        assert_ne!(items[0]["reason"].as_str().unwrap(), "");
        let stored: Vec<String> =
            sqlx::query_scalar("SELECT reason || headers FROM feed_rejections")
                .fetch_all(f.app.platform().db().read())
                .await
                .unwrap();
        assert!(stored.iter().all(|row| !row.contains("private body")), "no body");
        assert_eq!(f.stored(&feed).await, 0);
        let columns: Vec<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_info('feed_rejections')")
                .fetch_all(f.app.platform().db().read())
                .await
                .unwrap();
        assert!(!columns.iter().any(|name| name == "body"), "the table has no body column");
    }

    #[tokio::test]
    async fn a_feed_takes_a_burst_then_answers_429_with_retry_after() {
        let f = fixture().await;
        let feed = f.open_feed().await;
        let other = f.open_feed().await;
        for _ in 0..120 {
            f.deliver(&feed, &[], "{}").await.expect(StatusCode::OK);
        }
        let limited = f.deliver(&feed, &[], "{}").await;
        limited.expect(StatusCode::TOO_MANY_REQUESTS);
        let wait: u32 = limited.headers["retry-after"].to_str().unwrap().parse().unwrap();
        assert!(wait >= 1, "Retry-After is whole seconds");
        f.deliver(&other, &[], "{}").await.expect(StatusCode::OK);
    }

    #[tokio::test]
    async fn a_script_verifier_accepts_rejects_and_takes_the_event_id() {
        let f = fixture().await;
        f.put_secret("SIGNING", "s3cret").await;
        let feed = f.script_feed("Custom").await;
        f.script(
            "feeds.verify",
            &feed,
            "export default function (input, ctx) {
                const h = input.request.headers;
                if (h['x-token'] !== ctx.secrets.SIGNING) return { accept: false, reason: 'bad token' };
                return { accept: true, event_id: h['x-id'] };
            }",
        )
        .await;

        let no = f.deliver(&feed, &[("x-token", "nope")], "{}").await;
        no.expect(StatusCode::UNAUTHORIZED);
        let items = f.rejections(&feed).await;
        assert_eq!(items[0]["reason"], "bad token");

        let ok = [("x-token", "s3cret"), ("x-id", "evt_1")];
        f.deliver(&feed, &ok, r#"{"a":1}"#).await.expect(StatusCode::OK);
        f.deliver(&feed, &ok, r#"{"a":1}"#).await.expect(StatusCode::OK);
        assert_eq!(f.stored(&feed).await, 1, "the script's event ID drops the repeat");
        let events = f
            .member
            .client
            .get(&f.project_path(&format!("feeds/{}/events", feed["id"].as_str().unwrap())))
            .await;
        assert_eq!(events["items"][0]["provider_event_id"], "evt_1");
        assert_eq!(events["items"][0]["verified_by"], "script");
        assert_eq!(f.rejections(&feed).await.len(), 1, "an accepted delivery adds none");
    }

    #[tokio::test]
    async fn a_script_verifier_that_fails_or_is_missing_answers_503_and_records_it() {
        let f = fixture().await;

        let bare = f.script_feed("Bare").await;
        f.deliver(&bare, &[], "{}").await.expect(StatusCode::SERVICE_UNAVAILABLE);
        let items = f.rejections(&bare).await;
        assert!(items[0]["reason"].as_str().unwrap().contains("no verifier script"));

        let throws = f.script_feed("Throws").await;
        f.script("feeds.verify", &throws, "export default () => { throw new Error('boom'); }")
            .await;
        f.deliver(&throws, &[], "{}").await.expect(StatusCode::SERVICE_UNAVAILABLE);
        let reason = f.rejections(&throws).await[0]["reason"].as_str().unwrap().to_owned();
        assert!(reason.contains("boom") && reason.contains("error"), "{reason}");

        let invalid = f.script_feed("Invalid").await;
        f.script("feeds.verify", &invalid, "export default () => ({ accept: 'yes' })").await;
        f.deliver(&invalid, &[], "{}").await.expect(StatusCode::SERVICE_UNAVAILABLE);
        assert!(
            f.rejections(&invalid).await[0]["reason"].as_str().unwrap().contains("invalid_output")
        );

        for feed in [&bare, &throws, &invalid] {
            assert_eq!(f.stored(feed).await, 0, "fails closed");
        }
    }

    #[tokio::test]
    async fn a_verifier_run_record_keeps_header_names_and_never_their_values() {
        let f = fixture().await;
        let feed = f.script_feed("Custom").await;
        let ok = f
            .script(
                "feeds.verify",
                &feed,
                "export default function (input) {
                    const h = input.request.headers;
                    console.log(Object.keys(h).join(','));
                    console.log(JSON.stringify(h));
                    return { accept: true, reason: h['x-api-key'] };
                }",
            )
            .await;
        let headers = [("x-api-key", "key-0123456789"), ("authorization", "Bearer tok-987654")];
        f.deliver(&feed, &headers, "{}").await.expect(StatusCode::OK);
        let runs = f.wait_for_runs(&ok, 1).await;
        let run = f.run(&ok, &runs[0]).await;
        let text = run.to_string();
        assert!(text.contains("x-api-key") && text.contains("authorization"), "names stay: {text}");
        assert!(!text.contains("key-0123456789") && !text.contains("tok-987654"), "{text}");
        assert!(text.contains("[header:x-api-key]"), "values are marked: {text}");

        let leaky = f.script_feed("Leaky").await;
        f.script(
            "feeds.verify",
            &leaky,
            "export default (input) => { throw new Error(input.request.headers.authorization); }",
        )
        .await;
        f.deliver(&leaky, &headers, "{}").await.expect(StatusCode::SERVICE_UNAVAILABLE);
        let reason = f.rejections(&leaky).await[0]["reason"].as_str().unwrap().to_owned();
        assert!(!reason.contains("tok-987654"), "the 503 reason: {reason}");
    }

    #[tokio::test]
    async fn event_received_scripts_fetch_with_the_stored_event() {
        let f = fixture().await;
        let feed = f.open_feed().await;
        let other = f.open_feed().await;
        f.script(
            "feeds.event_received",
            &feed,
            "export default async function (input, ctx) {
                await ctx.fetch('https://hooks.test/in', {
                    method: 'POST',
                    json: { feed: input.feed.name, seq: input.event.seq, body: input.event.body },
                });
            }",
        )
        .await;
        f.deliver(&other, &[], "not ours").await.expect(StatusCode::OK);
        f.deliver(&feed, &[("content-type", "text/plain")], "hello").await.expect(StatusCode::OK);
        let stats = f.app.run_jobs().await;
        assert_eq!((stats.done, stats.retried, stats.dead), (1, 0, 0));
        let requests = f.http.requests();
        assert_eq!(requests.len(), 1, "only the bound feed's event runs the script");
        assert_eq!(requests[0].url, "https://hooks.test/in");
        let sent: Value = serde_json::from_slice(&requests[0].body).unwrap();
        assert_eq!(sent, json!({ "feed": "Open", "seq": 1, "body": "hello" }));

        let points = f.member.client.get(&f.project_path("scripts/hooks")).await;
        let point = points["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "feeds.verify")
            .unwrap();
        assert_eq!(point["target"]["id"], "feeds.feed");
        assert_eq!(point["caps"], json!({ "secrets": true, "fetch": false }));
        let feed_points =
            f.member.client.get(&f.project_path("scripts/hooks?target_kind=feeds.feed")).await;
        assert!(
            feed_points["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| p["target"]["id"] == "feeds.feed")
        );
    }

    #[tokio::test]
    async fn deleting_a_feed_deletes_its_scripts_and_their_runs() {
        let f = fixture().await;
        let gone = f.open_feed().await;
        let kept = f.open_feed().await;
        let source = "export default () => ({ ok: true })";
        let doomed = f.script("feeds.event_received", &gone, source).await;
        let spared = f.script("feeds.event_received", &kept, source).await;
        f.deliver(&gone, &[], "a").await.expect(StatusCode::OK);
        f.deliver(&kept, &[], "b").await.expect(StatusCode::OK);
        f.app.run_jobs().await;
        f.wait_for_runs(&doomed, 1).await;
        f.wait_for_runs(&spared, 1).await;

        let feed_path = f.project_path(&format!("feeds/{}", gone["id"].as_str().unwrap()));
        f.admin.client.delete(&feed_path).await.expect(StatusCode::NO_CONTENT);
        let script_path =
            |script: &Value| f.project_path(&format!("scripts/{}", script["id"].as_str().unwrap()));
        f.admin.client.get(&script_path(&doomed)).await.expect(StatusCode::NOT_FOUND);
        f.admin.client.get(&script_path(&spared)).await.expect(StatusCode::OK);
        let runs: i64 = sqlx::query_scalar("SELECT count(*) FROM script_runs")
            .fetch_one(f.app.platform().db().read())
            .await
            .unwrap();
        assert_eq!(runs, 1, "the other feed keeps its run");
    }

    #[tokio::test]
    async fn rotating_the_key_retires_the_old_url_at_once() {
        let f = fixture().await;
        let feed = f.open_feed().await;
        assert_eq!(feed["key_rotated_at"], Value::Null);
        f.deliver(&feed, &[], "{}").await.expect(StatusCode::OK);
        let path = f.project_path(&format!("feeds/{}/rotate-key", feed["id"].as_str().unwrap()));
        let rotated = f.admin.client.post(&path, &json!({})).await;
        rotated.expect(StatusCode::OK);
        assert_ne!(rotated["ingest_url"], feed["ingest_url"]);
        assert!(rotated["key_rotated_at"].is_string());
        f.deliver(&feed, &[], "{}").await.expect(StatusCode::NOT_FOUND);
        f.deliver(&rotated.body, &[], "{}").await.expect(StatusCode::OK);
        assert_eq!(f.stored(&feed).await, 2, "the events stay with the feed");
    }

    #[tokio::test]
    async fn a_verified_discord_ping_is_answered_and_not_stored() {
        let f = fixture().await;
        let signer = SigningKey::from_bytes(&[7; 32]);
        f.put_secret("DISCORD_KEY", &hex::encode(signer.verifying_key().to_bytes())).await;
        let feed = f
            .create(json!({
                "name": "Discord",
                "verifier": { "preset": "discord", "secrets": ["DISCORD_KEY"] },
            }))
            .await;
        let deliver = |body: &'static str| {
            let signature =
                hex::encode(signer.sign(format!("1700000000{body}").as_bytes()).to_bytes());
            let feed = feed.clone();
            let f = &f;
            async move {
                f.deliver(
                    &feed,
                    &[("x-signature-ed25519", &signature), ("x-signature-timestamp", "1700000000")],
                    body,
                )
                .await
            }
        };
        let ping = deliver(r#"{"type":1}"#).await;
        ping.expect(StatusCode::OK);
        assert_eq!(ping.body, json!({ "type": 1 }));
        assert_eq!(f.stored(&feed).await, 0, "a handshake is not an event");

        let command = deliver(r#"{"type":2,"data":{"name":"hi"}}"#).await;
        command.expect(StatusCode::OK);
        assert_eq!(command.body, json!({ "ok": true }));
        assert_eq!(f.stored(&feed).await, 1);

        let forged = f.deliver(&feed, &[], r#"{"type":1}"#).await;
        forged.expect(StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn bodies_up_to_eight_mebibytes_are_allowed() {
        let f = fixture().await;
        let feed = f
            .create(json!({
                "name": "Big", "verifier": { "kind": "none" }, "max_body_bytes": 8_388_608,
            }))
            .await;
        assert_eq!(feed["max_body_bytes"], 8_388_608);
        let path = f.project_path(&format!("feeds/{}", feed["id"].as_str().unwrap()));
        f.admin
            .client
            .patch(&path, &json!({ "max_body_bytes": 8_388_609 }))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
    }
}
