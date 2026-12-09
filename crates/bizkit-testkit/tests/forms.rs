//! The forms module: operations, the public ingest route and the
//! `forms.submission_created` hook point.

#[cfg(test)]
mod forms {
    use std::sync::Arc;

    use axum_test::TestResponse;
    use bizkit_core::egress::{HttpClient, RecordingHttp};
    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use bizkit_core::ops::Role;
    use bizkit_forms::FormsModule;
    use bizkit_scripts::ScriptsModule;
    use bizkit_testkit::{SignedIn, TestApp};
    use http::{HeaderName, HeaderValue, StatusCode, header};
    use serde_json::{Value, json};

    const FORM_TYPE: &str = "application/x-www-form-urlencoded";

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
            .module(FormsModule::new())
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

    impl Fixture {
        fn base(&self) -> String {
            format!("/api/v1/workspaces/{}/projects/{}/forms", self.workspace, self.project)
        }

        async fn create(&self, body: Value) -> Value {
            let created = self.admin.client.post(&self.base(), &body).await;
            created.expect(StatusCode::CREATED);
            created.body
        }

        async fn post(&self, key: &str, content_type: &str, body: &str) -> TestResponse {
            self.post_with(key, content_type, body, &[]).await
        }

        async fn post_with(
            &self,
            key: &str,
            content_type: &str,
            body: &str,
            extra: &[(HeaderName, &str)],
        ) -> TestResponse {
            let mut request = self
                .app
                .server()
                .post(&format!("/f/{key}"))
                .content_type(content_type)
                .bytes(body.to_owned().into());
            for (name, value) in extra {
                request = request.add_header(name.clone(), HeaderValue::from_str(value).unwrap());
            }
            request.await
        }

        async fn submissions(&self, form: &Value) -> Value {
            let path =
                format!("{}/{}/submissions?status=all", self.base(), form["id"].as_str().unwrap());
            let got = self.admin.client.get(&path).await;
            got.expect(StatusCode::OK);
            got.body
        }

        async fn jobs(&self) -> i64 {
            sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'scripts.run'")
                .fetch_one(self.app.platform().db().read())
                .await
                .unwrap()
        }
    }

    fn key(form: &Value) -> &str {
        form["public_key"].as_str().unwrap()
    }

    #[tokio::test]
    async fn forms_are_created_read_changed_and_deleted() {
        let f = fixture().await;
        let form = f.create(json!({ "name": " Contact " })).await;
        assert_eq!(form["name"], "Contact");
        assert_eq!(form["enabled"], true);
        assert!(form["redirect_url"].is_null());
        assert_eq!(key(&form).len(), 32, "a random key");
        assert_eq!(
            form["endpoint"],
            format!("http://localhost:8484/f/{}", key(&form)),
            "an absolute endpoint under the public URL"
        );
        let other = f.create(json!({ "name": "Another" })).await;
        assert_ne!(key(&form), key(&other), "keys are unique");

        let path = format!("{}/{}", f.base(), form["id"].as_str().unwrap());
        let got = f.member.client.get(&path).await;
        got.expect(StatusCode::OK);
        assert_eq!(got.body, form);
        let list = f.member.client.get(&f.base()).await;
        let names: Vec<&str> =
            list["items"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Another", "Contact"], "by name");

        let changed = f
            .admin
            .client
            .patch(
                &path,
                &json!({ "name": "Renamed", "enabled": false, "redirect_url": "https://example.com/thanks" }),
            )
            .await;
        changed.expect(StatusCode::OK);
        assert_eq!(changed["name"], "Renamed");
        assert_eq!(changed["enabled"], false);
        assert_eq!(changed["redirect_url"], "https://example.com/thanks");
        assert_eq!(changed["public_key"], form["public_key"], "the key does not change");
        let cleared = f.admin.client.patch(&path, &json!({ "redirect_url": "" })).await;
        assert!(cleared["redirect_url"].is_null(), "an empty text clears it");
        assert_eq!(cleared["name"], "Renamed", "other fields stay");

        f.admin.client.delete(&path).await.expect(StatusCode::NO_CONTENT);
        f.admin.client.get(&path).await.expect(StatusCode::NOT_FOUND);
        f.admin.client.delete(&path).await.expect(StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn bad_input_and_anonymous_calls_are_refused() {
        let f = fixture().await;
        f.admin
            .client
            .post(&f.base(), &json!({ "name": "  " }))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        for bad in ["/relative", "javascript:alert(1)", "ftp://example.com/x"] {
            let refused =
                f.admin.client.post(&f.base(), &json!({ "name": "x", "redirect_url": bad })).await;
            refused.expect(StatusCode::UNPROCESSABLE_ENTITY);
            assert!(refused.text.contains("redirect_url"), "names the field for {bad}");
        }
        f.admin
            .client
            .post(&f.base(), &json!({ "name": "x", "bogus": 1 }))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        let form = f.create(json!({ "name": "Contact" })).await;
        let path = format!("{}/{}", f.base(), form["id"].as_str().unwrap());
        f.admin
            .client
            .patch(&path, &json!({ "redirect_url": "nope" }))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        f.app.client().get(&f.base()).await.expect(StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn urlencoded_and_json_posts_are_stored_with_every_field() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact" })).await;

        let sent = f
            .post_with(
                key(&form),
                FORM_TYPE,
                "name=Ada+Lovelace&topic=a&topic=b&_gotcha=&_next=%2Fx&blank=+",
                &[
                    (header::USER_AGENT, "TestAgent/1.0"),
                    (header::REFERER, "https://example.com/contact"),
                ],
            )
            .await;
        sent.assert_status(StatusCode::OK);
        let json_post = f
            .post(
                key(&form),
                "application/json",
                r#"{"name":"Grace","age":36,"ok":true,"tags":["x","y"]}"#,
            )
            .await;
        json_post.assert_status(StatusCode::CREATED);
        json_post.assert_json(&json!({ "ok": true }));

        let list = f.submissions(&form).await;
        let items = list["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(
            items[0]["data"],
            json!({ "name": "Grace", "age": "36", "ok": "true", "tags": ["x", "y"] })
        );
        assert_eq!(items[0]["status"], "inbox");
        assert_eq!(
            items[1]["data"],
            json!({ "name": "Ada Lovelace", "topic": ["a", "b"] }),
            "control and blank fields are dropped"
        );
        assert_eq!(items[1]["user_agent"], "TestAgent/1.0");
        assert_eq!(items[1]["referer"], "https://example.com/contact");
        assert!(items[0]["user_agent"].is_null());
    }

    #[tokio::test]
    async fn a_browser_post_gets_a_redirect_or_a_thanks_page() {
        let f = fixture().await;
        let plain = f.create(json!({ "name": "Plain" })).await;
        let thanks = f.post(key(&plain), FORM_TYPE, "a=1").await;
        thanks.assert_status(StatusCode::OK);
        let csp = thanks.header(header::CONTENT_SECURITY_POLICY);
        assert_eq!(csp.to_str().unwrap(), "default-src 'none'");
        assert!(thanks.text().contains("Thanks!"));
        assert!(thanks.header(header::CONTENT_TYPE).to_str().unwrap().starts_with("text/html"));

        let redirecting = f
            .create(json!({ "name": "Redirecting", "redirect_url": "https://example.com/thanks?a=b&c=d" }))
            .await;
        let redirected = f.post(key(&redirecting), FORM_TYPE, "a=1").await;
        redirected.assert_status(StatusCode::SEE_OTHER);
        assert_eq!(
            redirected.header(header::LOCATION).to_str().unwrap(),
            "https://example.com/thanks?a=b&c=d"
        );
        let json_client = f
            .post_with(key(&redirecting), FORM_TYPE, "a=1", &[(header::ACCEPT, "application/json")])
            .await;
        json_client.assert_status(StatusCode::CREATED);
        json_client.assert_json(&json!({ "ok": true }));
    }

    #[tokio::test]
    async fn the_route_allows_any_origin() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact" })).await;
        let preflight = f
            .app
            .server()
            .method(http::Method::OPTIONS, &format!("/f/{}", key(&form)))
            .add_header(header::ORIGIN, HeaderValue::from_static("https://static.example.org"))
            .add_header(header::ACCESS_CONTROL_REQUEST_METHOD, HeaderValue::from_static("POST"))
            .add_header(
                header::ACCESS_CONTROL_REQUEST_HEADERS,
                HeaderValue::from_static("content-type"),
            )
            .await;
        preflight.assert_status_ok();
        assert_eq!(preflight.header(header::ACCESS_CONTROL_ALLOW_ORIGIN).to_str().unwrap(), "*");
        let posted = f
            .post_with(
                key(&form),
                FORM_TYPE,
                "a=1",
                &[(header::ORIGIN, "https://static.example.org")],
            )
            .await;
        assert_eq!(posted.header(header::ACCESS_CONTROL_ALLOW_ORIGIN).to_str().unwrap(), "*");
    }

    #[tokio::test]
    async fn unknown_and_disabled_forms_answer_404() {
        let f = fixture().await;
        let unknown = f.post("0123456789abcdef0123456789abcdef", FORM_TYPE, "a=1").await;
        unknown.assert_status(StatusCode::NOT_FOUND);
        let form = f.create(json!({ "name": "Off", "enabled": false })).await;
        f.post(key(&form), FORM_TYPE, "a=1").await.assert_status(StatusCode::NOT_FOUND);
        let path = format!("{}/{}", f.base(), form["id"].as_str().unwrap());
        f.admin.client.patch(&path, &json!({ "enabled": true })).await.expect(StatusCode::OK);
        f.post(key(&form), FORM_TYPE, "a=1").await.assert_status(StatusCode::OK);
        f.admin.client.patch(&path, &json!({ "enabled": false })).await.expect(StatusCode::OK);
        f.post(key(&form), FORM_TYPE, "a=1").await.assert_status(StatusCode::NOT_FOUND);
        assert_eq!(f.submissions(&form).await["items"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn the_body_and_field_caps_hold() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact" })).await;
        let huge = format!("a={}", "x".repeat(64 * 1024 + 1));
        f.post(key(&form), FORM_TYPE, &huge).await.assert_status(StatusCode::BAD_REQUEST);
        let fields = (0..101).map(|i| format!("k{i}=v")).collect::<Vec<_>>().join("&");
        let many = f
            .post_with(key(&form), FORM_TYPE, &fields, &[(header::ACCEPT, "application/json")])
            .await;
        many.assert_status(StatusCode::BAD_REQUEST);
        assert_eq!(many.json::<Value>()["error"]["code"], "bad_request");
        let hundred = (0..100).map(|i| format!("k{i}=v")).collect::<Vec<_>>().join("&");
        f.post(key(&form), FORM_TYPE, &hundred).await.assert_status(StatusCode::OK);
        f.post(key(&form), "text/plain", "a=1").await.assert_status(StatusCode::BAD_REQUEST);
        f.post(key(&form), "application/json", "{").await.assert_status(StatusCode::BAD_REQUEST);
        let html = f.post(key(&form), "multipart/form-data; boundary=x", "").await;
        html.assert_status(StatusCode::BAD_REQUEST);
        assert!(html.text().contains("Go back and try again"), "an HTML error page for browsers");
        assert_eq!(
            f.submissions(&form).await["items"].as_array().unwrap().len(),
            1,
            "only the valid post"
        );
    }

    #[tokio::test]
    async fn a_filled_honeypot_is_stored_as_spam_and_runs_no_script() {
        let f = fixture().await;
        let form =
            f.create(json!({ "name": "Contact", "redirect_url": "https://example.com/ok" })).await;
        let script = json!({
            "hook": "forms.submission_created", "name": "Notify",
            "source": "export default () => ({ ok: true })", "target_kind": "forms.form", "target_id": form["id"],
        });
        f.admin.client.post(&f.scripts(), &script).await.expect(StatusCode::CREATED);

        let spam = f.post(key(&form), FORM_TYPE, "name=Bot&_gotcha=buy+now").await;
        spam.assert_status(StatusCode::SEE_OTHER);
        let real = f.post(key(&form), FORM_TYPE, "name=Ada").await;
        assert_eq!(real.status_code(), spam.status_code(), "the answer is the same");
        assert_eq!(
            real.header(header::LOCATION).to_str().unwrap(),
            spam.header(header::LOCATION).to_str().unwrap()
        );
        let as_json = f
            .post_with(key(&form), FORM_TYPE, "_gotcha=x", &[(header::ACCEPT, "application/json")])
            .await;
        as_json.assert_status(StatusCode::CREATED);
        as_json.assert_json(&json!({ "ok": true }));

        let items = f.submissions(&form).await["items"].clone();
        let statuses: Vec<&str> =
            items.as_array().unwrap().iter().map(|i| i["status"].as_str().unwrap()).collect();
        assert_eq!(statuses, ["spam", "inbox", "spam"]);
        assert_eq!(items[2]["spam_reason"], "honeypot");
        assert_eq!(items[2]["data"], json!({ "name": "Bot" }), "the honeypot itself is dropped");
        assert_eq!(f.jobs().await, 1, "only the real submission queued a script run");
    }

    #[tokio::test]
    async fn turning_the_feature_off_hides_the_route_and_the_operations() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact" })).await;
        f.post(key(&form), FORM_TYPE, "a=1").await.assert_status(StatusCode::OK);
        f.app.seed_disabled_feature(f.workspace, "forms").await;
        f.post(key(&form), FORM_TYPE, "a=1").await.assert_status(StatusCode::NOT_FOUND);
        f.admin.client.get(&f.base()).await.expect(StatusCode::FORBIDDEN);
        f.admin.client.post(&f.base(), &json!({ "name": "x" })).await.expect(StatusCode::FORBIDDEN);
    }

    impl Fixture {
        fn scripts(&self) -> String {
            format!("/api/v1/workspaces/{}/projects/{}/scripts", self.workspace, self.project)
        }
    }

    #[tokio::test]
    async fn a_script_on_the_form_posts_the_submission_with_a_secret() {
        let f = fixture().await;
        let secret = format!(
            "/api/v1/workspaces/{}/projects/{}/secrets/DISCORD_URL",
            f.workspace, f.project
        );
        f.admin
            .client
            .put(&secret, &json!({ "value": "https://discord.test/api/webhooks/1/token" }))
            .await
            .expect(StatusCode::OK);
        let form = f.create(json!({ "name": "Contact" })).await;
        let elsewhere = f.create(json!({ "name": "Elsewhere" })).await;

        let hooks =
            f.member.client.get(&format!("{}/hooks?target_kind=forms.form", f.scripts())).await;
        let point = hooks["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "forms.submission_created")
            .unwrap()
            .clone();
        assert_eq!(point["kind"], "async");
        assert_eq!(point["caps"], json!({ "secrets": true, "fetch": true }));
        assert_eq!(point["target"]["id"], "forms.form");

        let source = "export default async function (input, ctx) {
            await ctx.fetch(ctx.secrets.DISCORD_URL, {
                method: 'POST',
                json: { content: input.form.name + ': ' + input.submission.data.message },
            });
            return { id: input.submission.id };
        }";
        let created = f
            .admin
            .client
            .post(
                &f.scripts(),
                &json!({
                    "hook": "forms.submission_created", "name": "Discord",
                    "source": source, "target_kind": "forms.form", "target_id": form["id"],
                }),
            )
            .await;
        created.expect(StatusCode::CREATED);

        f.post(key(&elsewhere), FORM_TYPE, "message=not+for+us")
            .await
            .assert_status(StatusCode::OK);
        assert_eq!(f.jobs().await, 0, "a script bound to another form does not run");
        f.post(key(&form), FORM_TYPE, "message=Hello+there&name=Ada")
            .await
            .assert_status(StatusCode::OK);
        assert_eq!(f.jobs().await, 1);
        let stats = f.app.run_jobs().await;
        assert_eq!((stats.done, stats.retried, stats.dead), (1, 0, 0));

        let requests = f.http.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].url, "https://discord.test/api/webhooks/1/token");
        let sent: Value = serde_json::from_slice(&requests[0].body).unwrap();
        assert_eq!(sent, json!({ "content": "Contact: Hello there" }));

        let submission = f.submissions(&form).await["items"][0].clone();
        let runs = f
            .admin
            .client
            .get(&format!("{}/{}/runs", f.scripts(), created["id"].as_str().unwrap()))
            .await;
        assert_eq!(runs["items"][0]["status"], "ok");
        let run_path = format!(
            "{}/{}/runs/{}",
            f.scripts(),
            created["id"].as_str().unwrap(),
            runs["items"][0]["id"].as_str().unwrap()
        );
        let run = f.admin.client.get(&run_path).await;
        assert_eq!(run["output"], json!({ "id": submission["id"] }));
    }

    #[tokio::test]
    async fn deleting_a_form_deletes_its_scripts_and_their_runs() {
        let f = fixture().await;
        let gone = f.create(json!({ "name": "Gone" })).await;
        let kept = f.create(json!({ "name": "Kept" })).await;
        let mut scripts = Vec::new();
        for form in [&gone, &kept] {
            let body = json!({
                "hook": "forms.submission_created", "name": "Notify",
                "source": "export default () => ({ ok: true })",
                "target_kind": "forms.form", "target_id": form["id"],
            });
            let created = f.admin.client.post(&f.scripts(), &body).await;
            created.expect(StatusCode::CREATED);
            scripts.push(created.body);
            f.post(key(form), FORM_TYPE, "message=hi").await.assert_status(StatusCode::OK);
        }
        f.app.run_jobs().await;
        let run_count = || async {
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM script_runs")
                .fetch_one(f.app.platform().db().read())
                .await
                .unwrap()
        };
        assert_eq!(run_count().await, 2);

        let path = format!("{}/{}", f.base(), gone["id"].as_str().unwrap());
        f.admin.client.delete(&path).await.expect(StatusCode::NO_CONTENT);
        let script_path =
            |script: &Value| format!("{}/{}", f.scripts(), script["id"].as_str().unwrap());
        f.admin.client.get(&script_path(&scripts[0])).await.expect(StatusCode::NOT_FOUND);
        f.admin.client.get(&script_path(&scripts[1])).await.expect(StatusCode::OK);
        assert_eq!(run_count().await, 1, "the other form keeps its run");
    }

    #[tokio::test]
    async fn submissions_page_newest_first() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact" })).await;
        for n in 0..5 {
            f.post(key(&form), FORM_TYPE, &format!("n={n}")).await.assert_status(StatusCode::OK);
        }
        let path = format!("{}/{}/submissions", f.base(), form["id"].as_str().unwrap());
        let first = f.member.client.get(&format!("{path}?limit=2")).await;
        first.expect(StatusCode::OK);
        assert_eq!(first["items"].as_array().unwrap().len(), 2);
        assert_eq!(first["items"][0]["data"], json!({ "n": "4" }), "newest first");
        let before = first["next_before"].as_str().unwrap();
        let second = f.member.client.get(&format!("{path}?limit=2&before={before}")).await;
        assert_eq!(second["items"][0]["data"], json!({ "n": "2" }));
        let last_before = second["next_before"].as_str().unwrap();
        let last = f.member.client.get(&format!("{path}?limit=2&before={last_before}")).await;
        assert_eq!(last["items"].as_array().unwrap().len(), 1);
        assert!(last["next_before"].is_null(), "the last page has no cursor");

        let one = first["items"][0]["id"].as_str().unwrap();
        let got = f.member.client.get(&format!("{path}/{one}")).await;
        got.expect(StatusCode::OK);
        assert_eq!(got.body, first["items"][0]);
        f.member
            .client
            .get(&format!("{path}?limit=0"))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        f.member
            .client
            .get(&format!("{path}?limit=101"))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        let missing = format!("{path}/0190a5d0-0000-7000-8000-000000000001");
        f.member.client.get(&missing).await.expect(StatusCode::NOT_FOUND);

        let other = f.create(json!({ "name": "Other" })).await;
        let across = format!("{}/{}/submissions/{one}", f.base(), other["id"].as_str().unwrap());
        f.member.client.get(&across).await.expect(StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn another_workspace_cannot_read_a_form() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact" })).await;
        let stranger = f.app.seed_user("stranger@example.com").await;
        let other_ws = f.app.seed_workspace("other", &[(stranger.id, Role::Admin)]).await;
        let other_project = f.app.seed_project(other_ws, "site").await;
        let session = f.app.seed_session(stranger.id).await;
        let path = format!(
            "/api/v1/workspaces/{other_ws}/projects/{other_project}/forms/{}",
            form["id"].as_str().unwrap()
        );
        session.client.get(&path).await.expect(StatusCode::NOT_FOUND);
    }
}
