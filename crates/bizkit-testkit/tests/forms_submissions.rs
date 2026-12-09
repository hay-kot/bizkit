//! Submission actions, counts, the status filter, the CSV export and the
//! `ContactCaptured` event, through the app.

#[cfg(test)]
mod submissions {
    use std::sync::{Arc, Mutex};

    use bizkit_core::contacts::ContactCaptured;
    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use bizkit_core::jobs::{JobCtx, Subscriber};
    use bizkit_core::ops::{Role, TokenLevel};
    use bizkit_core::{Module, ModuleContext};
    use bizkit_forms::FormsModule;
    use bizkit_scripts::ScriptsModule;
    use bizkit_testkit::{SignedIn, TestApp};
    use http::{StatusCode, header};
    use serde_json::{Value, json};

    const FORM_TYPE: &str = "application/x-www-form-urlencoded";

    type Seen = Arc<Mutex<Vec<ContactCaptured>>>;

    #[derive(Debug, Clone)]
    struct Collects(Seen);

    impl Subscriber<ContactCaptured> for Collects {
        const NAME: &'static str = "collects";

        fn handle(
            &self,
            _cx: JobCtx,
            event: ContactCaptured,
        ) -> impl Future<Output = anyhow::Result<()>> + Send {
            if let Ok(mut seen) = self.0.lock() {
                seen.push(event);
            }
            std::future::ready(Ok(()))
        }
    }

    #[derive(Debug)]
    struct Mailing(Seen);

    impl Module for Mailing {
        fn name(&self) -> &'static str {
            "mailing"
        }

        fn describe(&self) -> &'static str {
            "Stands in for a module that wants contacts"
        }

        fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
            cx.subscribe::<ContactCaptured, _>(Collects(Arc::clone(&self.0)))
        }
    }

    struct Fixture {
        app: TestApp,
        workspace: WorkspaceId,
        project: ProjectId,
        admin: SignedIn,
        member: SignedIn,
        outsider: SignedIn,
        seen: Seen,
    }

    async fn fixture() -> Fixture {
        let seen = Seen::default();
        let app = TestApp::builder()
            .module(FormsModule::new())
            .module(ScriptsModule::new())
            .module(Mailing(Arc::clone(&seen)))
            .build()
            .await;
        let admin_user = app.seed_user("admin@example.com").await;
        let member_user = app.seed_user("member@example.com").await;
        let outsider_user = app.seed_user("outsider@example.com").await;
        let workspace = app
            .seed_workspace("acme", &[(admin_user.id, Role::Admin), (member_user.id, Role::Member)])
            .await;
        let elsewhere = app.seed_workspace("other", &[(outsider_user.id, Role::Admin)]).await;
        app.seed_project(elsewhere, "theirs").await;
        let project = app.seed_project(workspace, "site").await;
        let admin = app.seed_session(admin_user.id).await;
        let member = app.seed_session(member_user.id).await;
        let outsider = app.seed_session(outsider_user.id).await;
        Fixture { app, workspace, project, admin, member, outsider, seen }
    }

    impl Fixture {
        fn base(&self) -> String {
            format!("/api/v1/workspaces/{}/projects/{}/forms", self.workspace, self.project)
        }

        fn csv_path(&self, form: &Value, query: &str) -> String {
            format!(
                "/m/forms/workspaces/{}/projects/{}/forms/{}/export.csv{query}",
                self.workspace,
                self.project,
                id(form)
            )
        }

        async fn create(&self, body: Value) -> Value {
            let created = self.admin.client.post(&self.base(), &body).await;
            created.expect(StatusCode::CREATED);
            created.body
        }

        async fn post(&self, form: &Value, body: &str) {
            let response = self
                .app
                .server()
                .post(&format!("/f/{}", form["public_key"].as_str().unwrap()))
                .content_type(FORM_TYPE)
                .bytes(body.to_owned().into())
                .await;
            assert!(response.status_code().is_success() || response.status_code().is_redirection());
        }

        fn item(&self, form: &Value, submission: &Value) -> String {
            format!("{}/{}/submissions/{}", self.base(), id(form), id(submission))
        }

        async fn list(&self, form: &Value, query: &str) -> Value {
            let path = format!("{}/{}/submissions{query}", self.base(), id(form));
            let got = self.admin.client.get(&path).await;
            got.expect(StatusCode::OK);
            got.body
        }

        async fn script_jobs(&self) -> i64 {
            sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'scripts.run'")
                .fetch_one(self.app.platform().db().read())
                .await
                .unwrap()
        }

        async fn contacts(&self) -> Vec<ContactCaptured> {
            self.app.run_jobs().await;
            self.seen.lock().unwrap().clone()
        }
    }

    fn id(value: &Value) -> &str {
        value["id"].as_str().unwrap()
    }

    #[tokio::test]
    async fn a_submission_moves_between_inbox_and_spam_and_can_be_deleted() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact" })).await;
        let script = json!({
            "hook": "forms.submission_created", "name": "Notify",
            "source": "export default () => ({ ok: true })", "target_kind": "forms.form", "target_id": form["id"],
        });
        let scripts = format!("/api/v1/workspaces/{}/projects/{}/scripts", f.workspace, f.project);
        f.admin.client.post(&scripts, &script).await.expect(StatusCode::CREATED);
        f.post(&form, "name=Ada").await;
        f.post(&form, "name=Bob&_gotcha=x").await;
        assert_eq!(f.script_jobs().await, 1, "one inbox submission queued a run");

        let inbox = f.list(&form, "").await;
        assert_eq!(inbox["items"].as_array().unwrap().len(), 1, "inbox by default");
        let ada = inbox["items"][0].clone();
        let bob = f.list(&form, "?status=spam").await["items"][0].clone();
        assert_eq!(bob["spam_reason"], "honeypot");

        let marked = f.admin.client.patch(&f.item(&form, &ada), &json!({ "status": "spam" })).await;
        marked.expect(StatusCode::OK);
        assert_eq!(marked["status"], "spam");
        let restored =
            f.admin.client.patch(&f.item(&form, &bob), &json!({ "status": "inbox" })).await;
        restored.expect(StatusCode::OK);
        assert_eq!(restored["status"], "inbox");
        assert!(restored["spam_reason"].is_null(), "the reason goes with the move");
        assert_eq!(f.script_jobs().await, 1, "moving to the inbox runs no script");
        assert_eq!(f.list(&form, "").await["items"][0]["data"]["name"], "Bob");
        assert_eq!(f.list(&form, "?status=spam").await["items"][0]["data"]["name"], "Ada");

        f.admin
            .client
            .patch(&f.item(&form, &ada), &json!({ "status": "nope" }))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        f.member.client.delete(&f.item(&form, &ada)).await.expect(StatusCode::NO_CONTENT);
        f.admin.client.get(&f.item(&form, &ada)).await.expect(StatusCode::NOT_FOUND);
        f.admin.client.delete(&f.item(&form, &ada)).await.expect(StatusCode::NOT_FOUND);
        f.admin
            .client
            .patch(&f.item(&form, &ada), &json!({ "status": "inbox" }))
            .await
            .expect(StatusCode::NOT_FOUND);
        assert_eq!(f.list(&form, "?status=all").await["items"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn actions_need_write_access_inside_the_workspace() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact" })).await;
        f.post(&form, "name=Ada").await;
        let submission = f.list(&form, "").await["items"][0].clone();
        let path = f.item(&form, &submission);
        let body = json!({ "status": "spam" });

        let anonymous = f.app.client();
        anonymous.patch(&path, &body).await.expect(StatusCode::UNAUTHORIZED);
        anonymous.delete(&path).await.expect(StatusCode::UNAUTHORIZED);
        f.outsider.client.patch(&path, &body).await.expect(StatusCode::NOT_FOUND);
        f.outsider.client.delete(&path).await.expect(StatusCode::NOT_FOUND);

        let admin_id = f.app.seed_user("token-owner@example.com").await.id;
        let read = f.app.seed_token(f.workspace, TokenLevel::Read, admin_id).await;
        let reader = f.app.with_token(&read.secret);
        reader.patch(&path, &body).await.expect(StatusCode::FORBIDDEN);
        reader.delete(&path).await.expect(StatusCode::FORBIDDEN);
        reader.get(&path).await.expect(StatusCode::OK);
        assert_eq!(f.list(&form, "").await["items"].as_array().unwrap().len(), 1, "unchanged");
    }

    #[tokio::test]
    async fn forms_carry_counts_and_the_newest_inbox_time() {
        let f = fixture().await;
        let busy = f.create(json!({ "name": "Busy" })).await;
        let quiet = f.create(json!({ "name": "Quiet" })).await;
        assert_eq!(quiet["counts"], json!({ "inbox": 0, "spam": 0 }));
        assert!(quiet["last_submission_at"].is_null());

        f.post(&busy, "n=1").await;
        f.app.clock.advance(std::time::Duration::from_secs(60));
        f.post(&busy, "n=2").await;
        f.post(&busy, "n=3&_gotcha=x").await;

        let got = f.admin.client.get(&format!("{}/{}", f.base(), id(&busy))).await;
        got.expect(StatusCode::OK);
        assert_eq!(got["counts"], json!({ "inbox": 2, "spam": 1 }));
        let newest = got["last_submission_at"].as_str().unwrap().to_owned();
        let listed = f.admin.client.get(&f.base()).await;
        let items = listed["items"].as_array().unwrap();
        assert_eq!(items[0]["name"], "Busy");
        assert_eq!(items[0]["counts"], json!({ "inbox": 2, "spam": 1 }));
        assert_eq!(items[0]["last_submission_at"], newest);
        assert_eq!(items[1]["counts"], json!({ "inbox": 0, "spam": 0 }), "no submissions");

        let spam = f.list(&busy, "?status=spam").await["items"][0].clone();
        f.admin.client.delete(&f.item(&busy, &spam)).await.expect(StatusCode::NO_CONTENT);
        let again = f.admin.client.get(&format!("{}/{}", f.base(), id(&busy))).await;
        assert_eq!(again["counts"], json!({ "inbox": 2, "spam": 0 }));
    }

    #[tokio::test]
    async fn the_status_filter_pages_with_before() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact" })).await;
        for n in 0..3 {
            f.post(&form, &format!("n={n}")).await;
        }
        f.post(&form, "n=spam&_gotcha=x").await;

        let first = f.list(&form, "?limit=2").await;
        assert_eq!(first["items"].as_array().unwrap().len(), 2);
        let before = first["next_before"].as_str().unwrap();
        let second = f.list(&form, &format!("?limit=2&before={before}")).await;
        assert_eq!(second["items"].as_array().unwrap().len(), 1, "the inbox has three");
        assert!(second["next_before"].is_null());
        assert_eq!(f.list(&form, "?status=all").await["items"].as_array().unwrap().len(), 4);
        assert_eq!(f.list(&form, "?status=spam").await["items"].as_array().unwrap().len(), 1);
        let bad_path = format!("{}/{}/submissions?status=maybe", f.base(), id(&form));
        f.admin.client.get(&bad_path).await.expect(StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn the_csv_has_main_s_columns_and_defuses_formulas() {
        let f = fixture().await;
        let form = f
            .create(json!({
                "name": "Contact us!",
                "fields": [
                    { "name": "who", "kind": "text" },
                    { "name": "note", "kind": "text" },
                ],
            }))
            .await;
        f.post(&form, "who=Ada%2C+%22A%22&note=%3D1%2B1&extra=ignored").await;
        f.post(&form, "who=-5&note=%40sum").await;
        f.post(&form, "who=Bot&_gotcha=x").await;

        let got = f.admin.client.get(&f.csv_path(&form, "")).await;
        got.expect(StatusCode::OK);
        assert_eq!(got.headers[header::CONTENT_TYPE], "text/csv; charset=utf-8");
        let disposition = got.headers[header::CONTENT_DISPOSITION].to_str().unwrap().to_owned();
        assert!(
            disposition.starts_with("attachment; filename=\"contact-us-inbox-2026-12-08"),
            "{disposition}"
        );
        assert!(disposition.ends_with(".csv\""), "{disposition}");
        let lines: Vec<&str> = got.text.split("\r\n").collect();
        assert_eq!(lines[0], "id,created_at,status,who,note");
        assert_eq!(lines.len(), 4, "header, two rows, a trailing break");
        assert!(lines[1].ends_with(",inbox,'-5,'@sum"), "newest first: {}", lines[1]);
        assert!(lines[2].ends_with(",inbox,\"Ada, \"\"A\"\"\",'=1+1"), "{}", lines[2]);

        let spam = f.admin.client.get(&f.csv_path(&form, "?status=spam")).await;
        assert_eq!(spam.text.matches("\r\n").count(), 2, "header and one spam row");
        assert!(spam.text.contains(",spam,Bot,"));
        let all = f.admin.client.get(&f.csv_path(&form, "?status=all")).await;
        assert_eq!(all.text.matches("\r\n").count(), 4);
        f.admin
            .client
            .get(&f.csv_path(&form, "?status=what"))
            .await
            .expect(StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn undefined_forms_export_every_key_sorted_after_the_fixed_columns() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Loose" })).await;
        f.post(&form, "zeta=1&alpha=2").await;
        f.post(&form, "mid=3").await;
        let got = f.admin.client.get(&f.csv_path(&form, "")).await;
        assert_eq!(got.text.split("\r\n").next().unwrap(), "id,created_at,status,alpha,mid,zeta");
    }

    #[tokio::test]
    async fn the_csv_follows_the_operations_access_rules() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Contact" })).await;
        f.post(&form, "a=1").await;
        let path = f.csv_path(&form, "");

        f.app.client().get(&path).await.expect(StatusCode::UNAUTHORIZED);
        f.outsider.client.get(&path).await.expect(StatusCode::NOT_FOUND);
        f.member.client.get(&path).await.expect(StatusCode::OK);
        let missing = f.csv_path(&json!({ "id": "0190a5d0-0000-7000-8000-000000000009" }), "");
        f.admin.client.get(&missing).await.expect(StatusCode::NOT_FOUND);

        let owner = f.app.seed_user("token-owner@example.com").await.id;
        let read = f.app.seed_token(f.workspace, TokenLevel::Read, owner).await;
        f.app.with_token(&read.secret).get(&path).await.expect(StatusCode::OK);
        let elsewhere = f.app.seed_workspace("third", &[]).await;
        let foreign = f.app.seed_token(elsewhere, TokenLevel::Write, owner).await;
        f.app.with_token(&foreign.secret).get(&path).await.expect(StatusCode::NOT_FOUND);

        f.app.seed_disabled_feature(f.workspace, "forms").await;
        f.admin.client.get(&path).await.expect(StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn the_csv_stops_at_fifty_thousand_rows() {
        let f = fixture().await;
        let form = f.create(json!({ "name": "Big" })).await;
        let mut tx = f.app.platform().db().write().await.unwrap();
        sqlx::query(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 50010)
             INSERT INTO form_submissions
                 (id, workspace_id, project_id, form_id, status, data, created_at)
             SELECT printf('0190a5d0-0000-7000-8000-%012x', i), ?, ?, ?, 'inbox',
                    '{\"k\":\"v\"}', 1796688000000
             FROM n",
        )
        .bind(f.workspace)
        .bind(f.project)
        .bind(id(&form))
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();

        let got = f.admin.client.get(&f.csv_path(&form, "")).await;
        got.expect(StatusCode::OK);
        assert_eq!(got.text.matches("\r\n").count(), 50_001, "the header and 50,000 rows");
        assert!(got.text.contains("0190a5d0-0000-7000-8000-00000000c35a"), "the newest row");
        assert!(!got.text.contains("0190a5d0-0000-7000-8000-000000000001,"), "the oldest is cut");
    }

    #[tokio::test]
    async fn inbox_submissions_with_an_address_publish_contact_captured() {
        let f = fixture().await;
        let loose = f.create(json!({ "name": "Loose" })).await;
        f.post(&loose, "email=ada%40example.com&name=Ada+Lovelace").await;
        f.post(&loose, "email=not-an-address").await;
        f.post(&loose, "email=bot%40example.com&_gotcha=x").await;
        let defined = f
            .create(json!({
                "name": "Defined",
                "fields": [
                    { "name": "name", "kind": "text" },
                    { "name": "reply_to", "kind": "email" },
                ],
            }))
            .await;
        f.post(&defined, "name=Bob&reply_to=bob%40example.com").await;

        let seen = f.contacts().await;
        let got: Vec<(&str, Option<&str>, &str)> = seen
            .iter()
            .map(|c| (c.email.as_str(), c.name.as_deref(), c.source.id.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("ada@example.com", Some("Ada Lovelace"), id(&loose)),
                ("bob@example.com", Some("Bob"), id(&defined)),
            ],
            "spam and non-addresses publish nothing"
        );
        assert_eq!(seen[0].source.kind, "forms.form");
        assert_eq!(seen[0].scope.project_id(), f.project);

        let spam = f.list(&loose, "?status=spam").await["items"][0].clone();
        f.admin
            .client
            .patch(&f.item(&loose, &spam), &json!({ "status": "inbox" }))
            .await
            .expect(StatusCode::OK);
        assert_eq!(f.contacts().await.len(), 2, "a move to the inbox captures nobody");
    }
}
