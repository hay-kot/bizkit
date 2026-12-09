//! The forms decision pipeline through the app: field validation, the ALTCHA
//! challenge, the spam cap and the `forms.pre_validate` hook point.

#[cfg(test)]
mod pipeline {
    use std::time::Duration;

    use axum_test::TestResponse;
    use base64::Engine as _;
    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use bizkit_core::ops::Role;
    use bizkit_forms::FormsModule;
    use bizkit_scripts::ScriptsModule;
    use bizkit_testkit::{SignedIn, TestApp};
    use http::{HeaderValue, StatusCode, header};
    use serde_json::{Value, json};
    use sha2::Digest as _;

    const FORM_TYPE: &str = "application/x-www-form-urlencoded";

    struct Fixture {
        app: TestApp,
        workspace: WorkspaceId,
        project: ProjectId,
        admin: SignedIn,
    }

    async fn fixture() -> Fixture {
        let app = TestApp::builder()
            .module(FormsModule::new())
            .module(ScriptsModule::new())
            .build()
            .await;
        let admin_user = app.seed_user("admin@example.com").await;
        let workspace = app.seed_workspace("acme", &[(admin_user.id, Role::Admin)]).await;
        let project = app.seed_project(workspace, "site").await;
        let admin = app.seed_session(admin_user.id).await;
        Fixture { app, workspace, project, admin }
    }

    impl Fixture {
        fn base(&self) -> String {
            format!("/api/v1/workspaces/{}/projects/{}/forms", self.workspace, self.project)
        }

        fn scripts(&self) -> String {
            format!("/api/v1/workspaces/{}/projects/{}/scripts", self.workspace, self.project)
        }

        async fn create(&self, body: Value) -> Value {
            let created = self.admin.client.post(&self.base(), &body).await;
            created.expect(StatusCode::CREATED);
            created.body
        }

        async fn post(&self, form: &Value, content_type: &str, body: &str) -> TestResponse {
            self.app
                .server()
                .post(&format!("/f/{}", key(form)))
                .content_type(content_type)
                .bytes(body.to_owned().into())
                .await
        }

        async fn post_json(&self, form: &Value, body: &Value) -> TestResponse {
            self.post(form, "application/json", &body.to_string()).await
        }

        async fn challenge(&self, form: &Value) -> TestResponse {
            self.app.server().get(&format!("/f/{}/challenge", key(form))).await
        }

        async fn submissions(&self, form: &Value, status: &str) -> Vec<Value> {
            let all = self.all_submissions(form).await;
            all.into_iter().filter(|item| item["status"] == status).collect()
        }

        async fn all_submissions(&self, form: &Value) -> Vec<Value> {
            let path = format!(
                "{}/{}/submissions?limit=100&status=all",
                self.base(),
                form["id"].as_str().unwrap()
            );
            let got = self.admin.client.get(&path).await;
            got.expect(StatusCode::OK);
            got["items"].as_array().unwrap().clone()
        }

        async fn spam_rows(&self) -> i64 {
            sqlx::query_scalar("SELECT count(*) FROM form_submissions WHERE status = 'spam'")
                .fetch_one(self.app.platform().db().read())
                .await
                .unwrap()
        }

        async fn script_jobs(&self) -> i64 {
            sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'scripts.run'")
                .fetch_one(self.app.platform().db().read())
                .await
                .unwrap()
        }

        async fn pre_validate(&self, form: &Value, source: &str) -> Value {
            let created = self
                .admin
                .client
                .post(
                    &self.scripts(),
                    &json!({
                        "hook": "forms.pre_validate", "name": "Check",
                        "source": source, "target_kind": "forms.form", "target_id": form["id"],
                    }),
                )
                .await;
            created.expect(StatusCode::CREATED);
            created.body
        }

        async fn set_source(&self, script: &Value, source: &str) {
            let path = format!("{}/{}", self.scripts(), script["id"].as_str().unwrap());
            self.admin
                .client
                .patch(&path, &json!({ "source": source }))
                .await
                .expect(StatusCode::OK);
        }
    }

    fn key(form: &Value) -> &str {
        form["public_key"].as_str().unwrap()
    }

    fn reasons(items: &[Value]) -> Vec<&str> {
        items.iter().map(|item| item["spam_reason"].as_str().unwrap()).collect()
    }

    /// Solves `challenge` by brute force, the way the widget does.
    fn solve(challenge: &Value) -> String {
        let salt = challenge["salt"].as_str().unwrap();
        let target = challenge["challenge"].as_str().unwrap();
        let number = (0..=challenge["maxnumber"].as_u64().unwrap())
            .find(|n| hex::encode(sha2::Sha256::digest(format!("{salt}{n}"))) == target)
            .unwrap();
        let payload = json!({
            "algorithm": challenge["algorithm"],
            "challenge": target,
            "number": number,
            "salt": salt,
            "signature": challenge["signature"],
        });
        base64::engine::general_purpose::STANDARD.encode(payload.to_string())
    }

    fn contact_fields() -> Value {
        json!([
            { "name": "email", "kind": "email", "required": true },
            { "name": "message", "kind": "text", "max_length": 20 },
            { "name": "topic", "kind": "choice", "options": ["sales", "support"], "multiple": true },
        ])
    }

    #[tokio::test]
    async fn forms_keep_their_fields_and_bot_settings() {
        let f = fixture().await;
        let plain = f.create(json!({ "name": "Plain" })).await;
        assert_eq!(plain["fields"], json!([]));
        assert_eq!(plain["bot_check"], "honeypot");
        assert_eq!(plain["min_fill_ms"], 2000);
        assert_eq!(
            plain["challenge_url"],
            format!("{}/challenge", plain["endpoint"].as_str().unwrap())
        );
        assert!(plain.get("challenge_key").is_none(), "the signing key stays private");

        let form = f
            .create(json!({
                "name": "Contact", "fields": contact_fields(),
                "bot_check": "challenge", "min_fill_ms": 500,
            }))
            .await;
        assert_eq!(form["fields"][0]["name"], "email");
        assert_eq!(form["bot_check"], "challenge");
        assert_eq!(form["min_fill_ms"], 500);

        let path = format!("{}/{}", f.base(), form["id"].as_str().unwrap());
        let changed = f
            .admin
            .client
            .patch(&path, &json!({ "fields": [], "bot_check": "honeypot", "min_fill_ms": 0 }))
            .await;
        changed.expect(StatusCode::OK);
        assert_eq!(changed["fields"], json!([]));
        assert_eq!(changed["bot_check"], "honeypot");
        assert_eq!(changed["min_fill_ms"], 0);
        let kept = f.admin.client.patch(&path, &json!({ "name": "Renamed" })).await;
        assert_eq!(kept["bot_check"], "honeypot", "settings stay when left out");
    }

    #[tokio::test]
    async fn bad_field_definitions_are_refused() {
        let f = fixture().await;
        let too_many: Vec<Value> =
            (0..51).map(|i| json!({ "name": format!("f{i}"), "kind": "text" })).collect();
        let cases = [
            (json!({ "fields": [{ "name": "_hidden", "kind": "text" }] }), "fields[0].name"),
            (json!({ "fields": [{ "name": "altcha", "kind": "text" }] }), "fields[0].name"),
            (json!({ "fields": [{ "name": "a b", "kind": "text" }] }), "fields[0].name"),
            (
                json!({ "fields": [{ "name": "n", "kind": "text", "max_length": 10_001 }] }),
                "fields[0].max_length",
            ),
            (json!({ "fields": [{ "name": "n", "kind": "choice" }] }), "fields[0].options"),
            (
                json!({ "fields": [{ "name": "n", "kind": "text", "options": ["a"] }] }),
                "fields[0].options",
            ),
            (json!({ "fields": [{ "name": "n", "kind": "color" }] }), "fields[0].kind"),
            (json!({ "fields": too_many }), "fields"),
            (json!({ "min_fill_ms": 600_001 }), "min_fill_ms"),
            (json!({ "bot_check": "captcha" }), "bot_check"),
        ];
        for (extra, field) in cases {
            let mut body = json!({ "name": "Bad" });
            body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            let refused = f.admin.client.post(&f.base(), &body).await;
            refused.expect(StatusCode::UNPROCESSABLE_ENTITY);
            assert!(refused.text.contains(field), "{field} is named in {}", refused.text);
        }
        let form = f.create(json!({ "name": "Fine" })).await;
        let path = format!("{}/{}", f.base(), form["id"].as_str().unwrap());
        f.admin
            .client
            .patch(&path, &json!({ "fields": [{ "name": "_x", "kind": "text" }] }))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn validation_answers_422_as_json_or_an_html_page() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact", "fields": contact_fields() })).await;

        let bad = json!({ "email": "nope", "message": "x".repeat(21), "topic": ["other"] });
        let refused = f.post_json(&form, &bad).await;
        refused.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            refused.json::<Value>(),
            json!({
                "ok": false,
                "errors": {
                    "email": "must be an email address",
                    "message": "must be at most 20 characters",
                    "topic": "must be one of the options",
                },
            })
        );
        let missing = f.post_json(&form, &json!({ "message": "hi" })).await;
        missing.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(missing.json::<Value>()["errors"], json!({ "email": "is required" }));

        let page = f
            .app
            .server()
            .post(&format!("/f/{}", key(&form)))
            .content_type(FORM_TYPE)
            .add_header(
                header::REFERER,
                HeaderValue::from_static("https://example.com/contact?a=1&b=2"),
            )
            .bytes("email=%3Cb%3E&message=hi".into())
            .await;
        page.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
        assert!(page.header(header::CONTENT_TYPE).to_str().unwrap().starts_with("text/html"));
        let text = page.text();
        assert!(text.contains("<b>email</b> must be an email address"), "{text}");
        assert!(
            text.contains("href=\"https://example.com/contact?a=1&amp;b=2\""),
            "back link: {text}"
        );
        assert!(!text.contains("<b>&lt;"), "echoed values are not in the page");

        assert!(f.all_submissions(&form).await.is_empty(), "nothing stored for refused posts");

        let ok = f
            .post_json(
                &form,
                &json!({ "email": " ada@example.com ", "message": "hello", "topic": ["sales"], "extra": "dropped", "_gotcha": "" }),
            )
            .await;
        ok.assert_status(StatusCode::CREATED);
        let stored = f.submissions(&form, "inbox").await;
        assert_eq!(
            stored[0]["data"],
            json!({ "email": "ada@example.com", "message": "hello", "topic": ["sales"] }),
            "unknown fields are dropped, values trimmed, a multiple choice is a list"
        );
    }

    #[tokio::test]
    async fn spam_skips_validation_keeps_every_field_and_looks_accepted() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact", "fields": contact_fields() })).await;
        let script = json!({
            "hook": "forms.submission_created", "name": "Notify",
            "source": "export default () => null", "target_kind": "forms.form", "target_id": form["id"],
        });
        f.admin.client.post(&f.scripts(), &script).await.expect(StatusCode::CREATED);

        let bot = f
            .post_json(&form, &json!({ "email": "not an email", "other": "kept", "_gotcha": "x" }))
            .await;
        bot.assert_status(StatusCode::CREATED);
        bot.assert_json(&json!({ "ok": true }));
        let spam = f.submissions(&form, "spam").await;
        assert_eq!(reasons(&spam), ["honeypot"]);
        assert_eq!(spam[0]["data"], json!({ "email": "not an email", "other": "kept" }));
        assert_eq!(f.script_jobs().await, 0, "spam publishes no event");
    }

    #[tokio::test]
    async fn challenge_forms_check_the_proof_the_fill_time_and_replays() {
        let f = fixture().await;
        let form = f
            .create(json!({ "name": "Signup", "bot_check": "challenge", "min_fill_ms": 1000 }))
            .await;
        let script = json!({
            "hook": "forms.submission_created", "name": "Notify",
            "source": "export default () => null", "target_kind": "forms.form", "target_id": form["id"],
        });
        f.admin.client.post(&f.scripts(), &script).await.expect(StatusCode::CREATED);

        let issued = f.challenge(&form).await;
        issued.assert_status_ok();
        assert_eq!(issued.header(header::ACCESS_CONTROL_ALLOW_ORIGIN).to_str().unwrap(), "*");
        assert_eq!(issued.header(header::CACHE_CONTROL).to_str().unwrap(), "no-store");
        let challenge: Value = issued.json();
        assert_eq!(challenge["algorithm"], "SHA-256");
        assert_eq!(challenge["maxnumber"], 50_000);
        let proof = solve(&challenge);

        let preflight = f
            .app
            .server()
            .method(http::Method::OPTIONS, &format!("/f/{}/challenge", key(&form)))
            .add_header(header::ORIGIN, HeaderValue::from_static("https://static.example.org"))
            .add_header(header::ACCESS_CONTROL_REQUEST_METHOD, HeaderValue::from_static("GET"))
            .await;
        preflight.assert_status_ok();

        let body = |altcha: Option<&str>| {
            let mut body = json!({ "email": "a@b.io", "kept": "yes" });
            if let Some(altcha) = altcha {
                body["altcha"] = json!(altcha);
            }
            body
        };
        f.post_json(&form, &body(None)).await.assert_status(StatusCode::CREATED);
        f.post_json(&form, &body(Some("%%%"))).await.assert_status(StatusCode::CREATED);
        f.post_json(&form, &body(Some(&proof))).await.assert_status(StatusCode::CREATED);
        f.app.clock.advance(Duration::from_secs(2));
        f.post_json(&form, &body(Some(&proof))).await.assert_status(StatusCode::CREATED);
        f.post_json(&form, &body(Some(&proof))).await.assert_status(StatusCode::CREATED);

        let spam = f.submissions(&form, "spam").await;
        assert_eq!(
            reasons(&spam),
            ["replayed", "too fast", "bad proof", "missing proof"],
            "newest first"
        );
        assert_eq!(
            spam[0]["data"],
            json!({ "email": "a@b.io", "kept": "yes" }),
            "replays keep fields"
        );
        let inbox = f.submissions(&form, "inbox").await;
        assert_eq!(inbox.len(), 1, "one good submission");
        assert_eq!(
            inbox[0]["data"],
            json!({ "email": "a@b.io", "kept": "yes" }),
            "altcha is not stored"
        );
        assert_eq!(f.script_jobs().await, 1, "only the good one reached scripts");

        let stale: Value = f.challenge(&form).await.json();
        let stale_proof = solve(&stale);
        f.app.clock.advance(Duration::from_mins(61));
        f.post_json(&form, &body(Some(&stale_proof))).await.assert_status(StatusCode::CREATED);
        assert_eq!(reasons(&f.submissions(&form, "spam").await)[0], "expired");

        let other = f.create(json!({ "name": "Other", "bot_check": "challenge" })).await;
        let for_other = f.post_json(&other, &body(Some(&proof))).await;
        for_other.assert_status(StatusCode::CREATED);
        assert_eq!(
            reasons(&f.submissions(&other, "spam").await),
            ["bad proof"],
            "a challenge of another form does not verify"
        );
    }

    #[tokio::test]
    async fn only_challenge_forms_serve_challenges_and_honeypot_forms_ignore_fill_time() {
        let f = fixture().await;
        let plain = f.create(json!({ "name": "Plain", "min_fill_ms": 600_000 })).await;
        f.challenge(&plain).await.assert_status(StatusCode::NOT_FOUND);
        f.post_json(&plain, &json!({ "a": "1" })).await.assert_status(StatusCode::CREATED);
        assert_eq!(
            f.submissions(&plain, "inbox").await.len(),
            1,
            "no fill time without a challenge"
        );

        let off =
            f.create(json!({ "name": "Off", "bot_check": "challenge", "enabled": false })).await;
        f.challenge(&off).await.assert_status(StatusCode::NOT_FOUND);
        let unknown = f.app.server().get("/f/0123456789abcdef0123456789abcdef/challenge").await;
        unknown.assert_status(StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn used_challenges_are_deleted_by_the_periodic_job_once_expired() {
        let f = fixture().await;
        let form =
            f.create(json!({ "name": "Signup", "bot_check": "challenge", "min_fill_ms": 0 })).await;
        let count = || async {
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM form_used_challenges")
                .fetch_one(f.app.platform().db().read())
                .await
                .unwrap()
        };
        let first: Value = f.challenge(&form).await.json();
        f.post_json(&form, &json!({ "a": "1", "altcha": solve(&first) })).await;
        assert_eq!(count().await, 1);
        f.app.run_jobs().await;
        assert_eq!(count().await, 1, "a live challenge stays");
        f.app.clock.advance(Duration::from_hours(2));
        let second: Value = f.challenge(&form).await.json();
        f.post_json(&form, &json!({ "a": "1", "altcha": solve(&second) })).await;
        assert_eq!(count().await, 2, "a post does not clean up");
        f.app.run_jobs().await;
        assert_eq!(count().await, 1, "the job deleted the first row, which expired");
    }

    #[tokio::test]
    async fn spam_past_the_cap_is_dropped_and_still_answers_like_success() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact" })).await;
        for _ in 0..201 {
            let res = f.post(&form, FORM_TYPE, "name=Bot&_gotcha=x").await;
            res.assert_status(StatusCode::OK);
        }
        assert_eq!(f.submissions(&form, "spam").await.len(), 100, "a page of them");
        assert_eq!(f.spam_rows().await, 200, "the 201st was dropped");
        f.post(&form, FORM_TYPE, "name=Ada").await.assert_status(StatusCode::OK);
        assert_eq!(f.submissions(&form, "inbox").await.len(), 1, "real submissions still land");

        f.app.clock.advance(Duration::from_mins(61));
        f.post(&form, FORM_TYPE, "name=Bot&_gotcha=x").await.assert_status(StatusCode::OK);
        assert_eq!(f.spam_rows().await, 201, "an hour later spam is stored again");
    }

    const GATE: &str = "export default function (input) {
        const name = (input.fields.name || [''])[0];
        if (name === 'Mallory') return { action: 'reject', errors: { name: ['is blocked'] } };
        if (name === 'Casino') return { action: 'spam', reason: 'casino' };
        if (name === 'Explicit') return { action: 'accept' };
        if (input.fields._gotcha || input.fields.altcha) throw new Error('control field leaked');
    }";

    #[tokio::test]
    async fn pre_validate_scripts_accept_reject_or_flag_spam() {
        let f = fixture().await;
        let form = f
            .create(json!({
                "name": "Contact",
                "fields": [{ "name": "name", "kind": "text" }, { "name": "age", "kind": "number" }],
            }))
            .await;
        f.pre_validate(&form, GATE).await;

        for name in ["Ada", "Explicit"] {
            f.post_json(&form, &json!({ "name": name })).await.assert_status(StatusCode::CREATED);
        }
        let blocked = f.post_json(&form, &json!({ "name": "Mallory" })).await;
        blocked.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            blocked.json::<Value>(),
            json!({ "ok": false, "errors": { "name": "is blocked" } })
        );
        let page = f.post(&form, FORM_TYPE, "name=Mallory").await;
        page.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
        assert!(page.text().contains("<b>name</b> is blocked"), "html errors");

        let rejected_first = f.post_json(&form, &json!({ "name": "Mallory", "age": "old" })).await;
        assert_eq!(
            rejected_first.json::<Value>()["errors"],
            json!({ "name": "is blocked" }),
            "the script's verdict comes before field validation"
        );

        let casino = f.post_json(&form, &json!({ "name": "Casino", "age": "old" })).await;
        casino.assert_status(StatusCode::CREATED);
        casino.assert_json(&json!({ "ok": true }));
        let spam = f.submissions(&form, "spam").await;
        assert_eq!(reasons(&spam), ["casino"]);
        assert_eq!(
            spam[0]["data"],
            json!({ "name": "Casino", "age": "old" }),
            "validation skipped"
        );

        let still_validated = f.post_json(&form, &json!({ "name": "Ada", "age": "old" })).await;
        still_validated.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(still_validated.json::<Value>()["errors"], json!({ "age": "must be a number" }));
        assert_eq!(f.submissions(&form, "inbox").await.len(), 2, "Ada and Explicit");
    }

    #[tokio::test]
    async fn bot_spam_never_reaches_the_pre_validate_script() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact" })).await;
        f.pre_validate(&form, "export default () => ({ action: 'reject', errors: { x: ['no'] } })")
            .await;
        f.post_json(&form, &json!({ "name": "Bot", "_gotcha": "x" }))
            .await
            .assert_status(StatusCode::CREATED);
        assert_eq!(reasons(&f.submissions(&form, "spam").await), ["honeypot"]);
        f.post_json(&form, &json!({ "name": "Ada" }))
            .await
            .assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn a_failing_pre_validate_script_fails_open() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact" })).await;
        let script = f.pre_validate(&form, "export default () => null").await;
        let broken = [
            ("throws", "export default () => { throw new Error('boom'); }"),
            ("times out", "export default () => { for (;;) {} }"),
            ("returns an unknown action", "export default () => ({ action: 'maybe' })"),
            ("rejects without errors", "export default () => ({ action: 'reject' })"),
            ("returns text", "export default () => 'no'"),
        ];
        let mut stored = 0;
        for (what, source) in broken {
            f.set_source(&script, source).await;
            let res = f.post_json(&form, &json!({ "name": "Ada" })).await;
            assert_eq!(res.status_code(), StatusCode::CREATED, "a script that {what} fails open");
            stored += 1;
            assert_eq!(f.submissions(&form, "inbox").await.len(), stored, "{what}: stored");
        }
        assert!(f.submissions(&form, "spam").await.is_empty(), "nothing flagged");
    }

    #[tokio::test]
    async fn the_pre_validate_point_is_listed_with_its_contract() {
        let f = fixture().await;
        let hooks = f.admin.client.get(&format!("{}/hooks", f.scripts())).await;
        let point = hooks["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "forms.pre_validate")
            .unwrap()
            .clone();
        assert_eq!(point["kind"], "sync");
        assert_eq!(point["budget_ms"], 50);
        assert_eq!(point["on_failure"], "open");
        assert_eq!(point["caps"], json!({ "secrets": false, "fetch": false }));
        assert_eq!(point["target"]["id"], "forms.form");
        assert!(point["sample"]["fields"].is_object(), "a sample input");
    }
}
