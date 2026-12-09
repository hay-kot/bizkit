//! Forms mirrored into feeds through `RecordCaptured`.

#[cfg(test)]
mod feeds_mirror {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use bizkit_core::egress::{HttpClient, RecordingHttp};
    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use bizkit_core::ops::{Role, TokenLevel};
    use bizkit_feeds::FeedsModule;
    use bizkit_forms::FormsModule;
    use bizkit_scripts::ScriptsModule;
    use bizkit_testkit::{ApiResponse, SignedIn, TestApp};
    use http::{Method, StatusCode};
    use serde_json::{Value, json};

    const FORM_TYPE: &str = "application/x-www-form-urlencoded";

    struct Fixture {
        app: TestApp,
        http: Arc<RecordingHttp>,
        workspace: WorkspaceId,
        project: ProjectId,
        other_project: ProjectId,
        admin: SignedIn,
        read_token: String,
    }

    async fn fixture() -> Fixture {
        let http = Arc::new(RecordingHttp::new());
        let shared_http: Arc<dyn HttpClient> = Arc::<RecordingHttp>::clone(&http);
        let app = TestApp::builder()
            .module(FormsModule::new())
            .module(FeedsModule::new())
            .module(ScriptsModule::new())
            .http(shared_http)
            .build()
            .await;
        let admin_user = app.seed_user("admin@example.com").await;
        let workspace = app.seed_workspace("acme", &[(admin_user.id, Role::Admin)]).await;
        let project = app.seed_project(workspace, "site").await;
        let other_project = app.seed_project(workspace, "docs").await;
        let admin = app.seed_session(admin_user.id).await;
        let read_token = app.seed_token(workspace, TokenLevel::Read, admin_user.id).await.secret;
        Fixture { app, http, workspace, project, other_project, admin, read_token }
    }

    fn id(value: &Value) -> &str {
        value["id"].as_str().unwrap()
    }

    impl Fixture {
        fn path(&self, project: ProjectId, tail: &str) -> String {
            format!("/api/v1/workspaces/{}/projects/{project}/{tail}", self.workspace)
        }

        async fn create(&self, project: ProjectId, kind: &str, body: Value) -> Value {
            let created = self.admin.client.post(&self.path(project, kind), &body).await;
            created.expect(StatusCode::CREATED);
            created.body
        }

        async fn form(&self) -> Value {
            self.create(self.project, "forms", json!({ "name": "Contact" })).await
        }

        async fn feed(&self, project: ProjectId) -> Value {
            let body = json!({ "name": "Mirror", "verifier": { "kind": "none" } });
            self.create(project, "feeds", body).await
        }

        fn source_path(&self, feed: &Value, form: &Value) -> String {
            let tail = format!("feeds/{}/sources/forms.form/{}", id(feed), id(form));
            self.path(self.project, &tail)
        }

        async fn mirror(&self, feed: &Value, form: &Value) {
            let put = self.admin.client.put(&self.source_path(feed, form), &json!({})).await;
            put.expect(StatusCode::OK);
        }

        async fn submit(&self, form: &Value, body: &str) {
            let key = form["public_key"].as_str().unwrap();
            let response = self
                .app
                .server()
                .post(&format!("/f/{key}"))
                .content_type(FORM_TYPE)
                .bytes(body.to_owned().into())
                .await;
            assert!(response.status_code().is_success() || response.status_code().is_redirection());
            self.app.run_jobs().await;
        }

        async fn events(&self, feed: &Value) -> Vec<Value> {
            let path = self.path(self.project, &format!("feeds/{}/events", id(feed)));
            let page = self.admin.client.get(&path).await;
            page.expect(StatusCode::OK);
            page["items"].as_array().unwrap().clone()
        }

        async fn submissions(&self, form: &Value, status: &str) -> Vec<Value> {
            let path = self.path(self.project, &format!("forms/{}/submissions", id(form)));
            let page = self.admin.client.get(&format!("{path}?status={status}")).await;
            page.expect(StatusCode::OK);
            page["items"].as_array().unwrap().clone()
        }

        async fn set_status(&self, form: &Value, submission: &Value, status: &str) {
            let path = self
                .path(self.project, &format!("forms/{}/submissions/{}", id(form), id(submission)));
            let patched = self.admin.client.patch(&path, &json!({ "status": status })).await;
            patched.expect(StatusCode::OK);
            self.app.run_jobs().await;
        }

        async fn put_at(&self, tail: &str) -> ApiResponse {
            self.admin.client.put(&self.path(self.project, tail), &json!({})).await
        }

        async fn source_rows(&self) -> i64 {
            sqlx::query_scalar("SELECT count(*) FROM feed_sources")
                .fetch_one(self.app.platform().db().read())
                .await
                .unwrap()
        }
    }

    #[tokio::test]
    async fn an_inbox_submission_lands_in_a_mirroring_feed() {
        let f = fixture().await;
        let (form, feed, bystander) =
            (f.form().await, f.feed(f.project).await, f.feed(f.project).await);
        f.mirror(&feed, &form).await;
        f.submit(&form, "name=Ada&note=hi").await;

        let events = f.events(&feed).await;
        assert_eq!(events.len(), 1);
        let event = &events[0];
        let submission = &f.submissions(&form, "inbox").await[0];
        assert_eq!(event["origin"], format!("forms.form:{}", id(&form)));
        assert_eq!(event["content_type"], "application/json");
        assert_eq!(event["headers"]["x-bizkit-source"], format!("forms.form:{}", id(&form)));
        assert_eq!(event["provider_event_id"], submission["id"]);
        assert_eq!(event["verified_by"], "source");
        let body: Value = serde_json::from_str(event["body"].as_str().unwrap()).unwrap();
        assert_eq!(body["source"], json!({ "kind": "forms.form", "id": id(&form) }));
        assert_eq!(body["record_id"], submission["id"]);
        assert_eq!(body["data"]["fields"], json!({ "name": "Ada", "note": "hi" }));
        assert!(body["data"].get("ip").is_none(), "no address of the sender: {body}");
        assert_eq!(body["at"], submission["created_at"]);
        assert_eq!(f.events(&bystander).await.len(), 0, "a feed that mirrors nothing");

        let by_token = f
            .app
            .with_token(&f.read_token)
            .get(&format!("/api/v1/feeds/{}/events", id(&feed)))
            .await;
        by_token.expect(StatusCode::OK);
        assert_eq!(by_token["items"].as_array().unwrap().len(), 1, "through the token alias");
    }

    #[tokio::test]
    async fn spam_waits_for_not_spam_and_lands_once() {
        let f = fixture().await;
        let (form, feed) = (f.form().await, f.feed(f.project).await);
        f.mirror(&feed, &form).await;
        f.submit(&form, "name=Bob&_gotcha=x").await;
        assert_eq!(f.events(&feed).await.len(), 0, "spam stays out");

        let spam = f.submissions(&form, "spam").await[0].clone();
        f.set_status(&form, &spam, "inbox").await;
        assert_eq!(f.events(&feed).await.len(), 1, "released");
        f.set_status(&form, &spam, "inbox").await;
        f.set_status(&form, &spam, "spam").await;
        f.set_status(&form, &spam, "inbox").await;
        let events = f.events(&feed).await;
        assert_eq!(events.len(), 1, "a repeat is the same record");
        assert_eq!(events[0]["provider_event_id"], spam["id"]);
    }

    #[tokio::test]
    async fn a_disabled_feed_stores_nothing() {
        let f = fixture().await;
        let (form, feed) = (f.form().await, f.feed(f.project).await);
        f.mirror(&feed, &form).await;
        let feed_path = f.path(f.project, &format!("feeds/{}", id(&feed)));
        let off = f.admin.client.patch(&feed_path, &json!({ "enabled": false })).await;
        off.expect(StatusCode::OK);
        f.submit(&form, "name=Ada").await;
        let on = f.admin.client.patch(&feed_path, &json!({ "enabled": true })).await;
        on.expect(StatusCode::OK);
        assert_eq!(f.events(&feed).await.len(), 0, "nothing was kept while it was off");
        f.submit(&form, "name=Bob").await;
        assert_eq!(f.events(&feed).await.len(), 1);
    }

    #[tokio::test]
    async fn retention_prunes_mirrored_events_like_any_other() {
        let f = fixture().await;
        let (form, feed) = (f.form().await, f.feed(f.project).await);
        let feed_path = f.path(f.project, &format!("feeds/{}", id(&feed)));
        let capped = f.admin.client.patch(&feed_path, &json!({ "retention_count": 2 })).await;
        capped.expect(StatusCode::OK);
        f.mirror(&feed, &form).await;
        for name in ["a", "b", "c"] {
            f.submit(&form, &format!("name={name}")).await;
        }
        let events = f.events(&feed).await;
        let seqs: Vec<_> = events.iter().map(|event| event["seq"].as_i64().unwrap()).collect();
        assert_eq!(seqs, [2, 3]);
    }

    #[tokio::test]
    async fn deleting_the_form_or_the_feed_removes_the_source_rows() {
        let f = fixture().await;
        let (form, other_form) = (f.form().await, f.form().await);
        let (feed, other_feed) = (f.feed(f.project).await, f.feed(f.project).await);
        f.mirror(&feed, &form).await;
        f.mirror(&other_feed, &form).await;
        f.mirror(&other_feed, &other_form).await;
        assert_eq!(f.source_rows().await, 3);

        let form_path = f.path(f.project, &format!("forms/{}", id(&form)));
        f.admin.client.delete(&form_path).await.expect(StatusCode::NO_CONTENT);
        assert_eq!(f.source_rows().await, 1, "only the other form's row is left");
        let left = f
            .admin
            .client
            .get(&f.path(f.project, &format!("feeds/{}/sources", id(&other_feed))))
            .await;
        assert_eq!(left["items"][0]["source_id"], id(&other_form));

        let feed_path = f.path(f.project, &format!("feeds/{}", id(&other_feed)));
        f.admin.client.delete(&feed_path).await.expect(StatusCode::NO_CONTENT);
        assert_eq!(f.source_rows().await, 0, "the feed's rows go with it");
    }

    #[tokio::test]
    async fn a_feed_in_another_project_never_receives_the_event() {
        let f = fixture().await;
        let form = f.form().await;
        let elsewhere = f.feed(f.other_project).await;
        // The op refuses this pairing, so write the row the way a bug would.
        let mut tx = f.app.platform().db().write().await.unwrap();
        sqlx::query(
            "INSERT INTO feed_sources (workspace_id, project_id, feed_id, source_kind, source_id)
             VALUES (?, ?, ?, 'forms.form', ?)",
        )
        .bind(f.workspace.to_string())
        .bind(f.other_project.to_string())
        .bind(id(&elsewhere))
        .bind(id(&form))
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        assert_eq!(f.source_rows().await, 1);
        f.submit(&form, "name=Ada").await;
        let path = f.path(f.other_project, &format!("feeds/{}/events", id(&elsewhere)));
        let page = f.admin.client.get(&path).await;
        assert_eq!(page["items"].as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn mirrored_events_do_not_run_event_received_scripts() {
        let f = fixture().await;
        let (form, feed) = (f.form().await, f.feed(f.project).await);
        f.mirror(&feed, &form).await;
        let script = json!({
            "hook": "feeds.event_received", "name": "Post", "target_kind": "feeds.feed",
            "target_id": feed["id"],
            "source": "export default async (input, ctx) => { await ctx.fetch('https://hooks.test/in', { method: 'POST', json: {} }); }",
        });
        let created = f.admin.client.post(&f.path(f.project, "scripts"), &script).await;
        created.expect(StatusCode::CREATED);

        f.submit(&form, "name=Ada").await;
        assert_eq!(f.events(&feed).await.len(), 1);
        assert_eq!(f.http.requests().len(), 0, "the mirrored event ran no script");

        let key = feed["ingest_url"].as_str().unwrap().rsplit('/').next().unwrap().to_owned();
        let sent = f.app.client().send_raw(Method::POST, &format!("/in/{key}"), &[], b"x").await;
        sent.expect(StatusCode::OK);
        f.app.run_jobs().await;
        assert_eq!(f.http.requests().len(), 1, "a delivery to the same feed does");
    }

    #[tokio::test]
    async fn a_long_poll_wakes_for_a_mirrored_event() {
        let f = fixture().await;
        let (form, feed) = (f.form().await, f.feed(f.project).await);
        f.mirror(&feed, &form).await;
        let client = f.admin.client.clone();
        let path = f.path(f.project, &format!("feeds/{}/events?after=0&wait=25", id(&feed)));
        let started = Instant::now();
        let poll = tokio::spawn(async move { client.get(&path).await });
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!poll.is_finished(), "the poll is waiting");
        f.submit(&form, "name=Ada").await;
        let page: ApiResponse = poll.await.unwrap();
        page.expect(StatusCode::OK);
        assert_eq!(page["items"].as_array().unwrap().len(), 1);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[tokio::test]
    async fn sources_are_checked_and_listed_both_ways() {
        let f = fixture().await;
        let (form, feed) = (f.form().await, f.feed(f.project).await);
        let foreign_form = f.create(f.other_project, "forms", json!({ "name": "Elsewhere" })).await;

        f.put_at(&format!("feeds/{}/sources/nope.kind/x", id(&feed)))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        f.put_at(&format!("feeds/{}/sources/forms.form/{}", id(&feed), id(&foreign_form)))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        f.put_at(&format!("feeds/{}/sources/forms.form/not-an-id", id(&feed)))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        let gone = "0190a5d0-0000-7000-8000-000000000001";
        f.put_at(&format!("feeds/{gone}/sources/forms.form/{}", id(&form)))
            .await
            .expect(StatusCode::NOT_FOUND);

        f.mirror(&feed, &form).await;
        f.mirror(&feed, &form).await;
        let sources =
            f.admin.client.get(&f.path(f.project, &format!("feeds/{}/sources", id(&feed)))).await;
        assert_eq!(
            sources["items"],
            json!([{ "feed_id": id(&feed), "source_kind": "forms.form", "source_id": id(&form) }])
        );
        let find = format!("feeds/sources?source_kind=forms.form&source_id={}", id(&form));
        let found = f.admin.client.get(&f.path(f.project, &find)).await;
        assert_eq!(found["items"].as_array().unwrap().len(), 1);
        let none = f.admin.client.get(&f.path(f.other_project, &find)).await;
        assert_eq!(none["items"].as_array().unwrap().len(), 0, "scoped to the project");

        let read = f.app.with_token(&f.read_token);
        read.put(&f.source_path(&feed, &form), &json!({})).await.expect(StatusCode::FORBIDDEN);
        f.admin.client.delete(&f.source_path(&feed, &form)).await.expect(StatusCode::NO_CONTENT);
        f.admin.client.delete(&f.source_path(&feed, &form)).await.expect(StatusCode::NOT_FOUND);
        f.submit(&form, "name=Ada").await;
        assert_eq!(f.events(&feed).await.len(), 0, "a removed mirror stops");
    }
}
