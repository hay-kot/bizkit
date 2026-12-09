//! Script test cases: saved on a script, run against saved or unsaved
//! source, with fetch stubbed and secrets as placeholders.

#[cfg(test)]
mod script_tests {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Duration;

    use async_trait::async_trait;
    use bizkit_core::db::{ProjectScope, WorkspaceScope};
    use bizkit_core::egress::{HttpClient, RecordingHttp};
    use bizkit_core::hooks::{
        Caps, HookKind, HookPoint, HookSource, HookTarget, OnFailure, TargetEntity, TargetKind,
        TargetResolver,
    };
    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use bizkit_core::jobs::Event;
    use bizkit_core::ops::Role;
    use bizkit_core::{Module, ModuleContext, Platform};
    use bizkit_scripts::ScriptsModule;
    use bizkit_testkit::{SignedIn, TestApp};
    use http::StatusCode;
    use serde::{Deserialize, Serialize};
    use serde_json::{Value, json};

    static THING: TargetKind = TargetKind { id: "stest.thing", noun: "thing", plural: "things" };

    type Things = Arc<Mutex<BTreeMap<String, ProjectId>>>;

    #[derive(Debug)]
    struct ThingResolver(Things);

    #[async_trait]
    impl TargetResolver for ThingResolver {
        async fn find(
            &self,
            _platform: &Platform,
            _scope: &WorkspaceScope,
            ids: &[String],
        ) -> anyhow::Result<Vec<TargetEntity>> {
            let things = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            Ok(ids
                .iter()
                .filter_map(|id| {
                    things
                        .get(id)
                        .map(|project_id| TargetEntity { id: id.clone(), project_id: *project_id })
                })
                .collect())
        }
    }

    #[derive(Debug, Serialize, Deserialize)]
    struct ThingHappened {
        scope: ProjectScope,
        entity: String,
    }

    impl Event for ThingHappened {
        const NAME: &'static str = "stest.thing_happened";
    }

    fn sample() -> Value {
        json!({ "n": 1 })
    }

    fn needs_ok(value: &Value) -> Result<(), String> {
        if value.get("ok").is_some() { Ok(()) } else { Err("the result needs an ok field".into()) }
    }

    const CHECK: HookPoint = HookPoint {
        id: "stest.check",
        summary: "Checks a thing before it changes.",
        sample,
        kind: HookKind::Sync { budget: Duration::from_millis(50), output: needs_ok },
        target: Some(&THING),
        caps: Caps { secrets: true, fetch: false },
        on_failure: OnFailure::Closed,
        redact_input: &[],
        docs: bizkit_core::hooks::HookDocs::NONE,
    };

    const HAPPENED: HookPoint = HookPoint {
        id: "stest.happened",
        summary: "Runs after something happened to a thing.",
        sample,
        kind: HookKind::Async { event: ThingHappened::NAME },
        target: Some(&THING),
        caps: Caps { secrets: true, fetch: true },
        on_failure: OnFailure::Open,
        redact_input: &[],
        docs: bizkit_core::hooks::HookDocs::NONE,
    };

    struct HappenedSource;

    impl HookSource<ThingHappened> for HappenedSource {
        fn target(&self, event: &ThingHappened) -> Option<HookTarget> {
            Some(HookTarget { scope: event.scope, entity: event.entity.clone() })
        }

        fn input(
            &self,
            _platform: &Platform,
            event: &ThingHappened,
        ) -> impl Future<Output = anyhow::Result<Option<Value>>> + Send {
            std::future::ready(Ok(Some(json!({ "entity": event.entity }))))
        }
    }

    #[derive(Debug)]
    struct ThingsModule(Things);

    impl Module for ThingsModule {
        fn name(&self) -> &'static str {
            "stest"
        }

        fn describe(&self) -> &'static str {
            "Hook points for the script test tests"
        }

        fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
            cx.hook_target_kind(&THING, ThingResolver(Arc::clone(&self.0)))?;
            cx.sync_hook(CHECK)?;
            cx.async_hook::<ThingHappened, _>(HAPPENED, HappenedSource)
        }
    }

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
        let things = Things::default();
        things.lock().unwrap_or_else(PoisonError::into_inner).clear();
        let shared_http: Arc<dyn HttpClient> = Arc::<RecordingHttp>::clone(&http);
        let app = TestApp::builder()
            .module(ThingsModule(Arc::clone(&things)))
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
        things.lock().unwrap_or_else(PoisonError::into_inner).insert("thing-1".into(), project);
        let admin = app.seed_session(admin_user.id).await;
        let member = app.seed_session(member_user.id).await;
        Fixture { app, http, workspace, project, admin, member }
    }

    impl Fixture {
        fn base(&self) -> String {
            format!("/api/v1/workspaces/{}/projects/{}/scripts", self.workspace, self.project)
        }

        async fn create(&self, hook: &str, source: &str) -> String {
            let body = json!({
                "target_kind": "stest.thing", "target_id": "thing-1", "hook": hook,
                "name": hook, "source": source,
            });
            let created = self.admin.client.post(&self.base(), &body).await;
            created.expect(StatusCode::CREATED);
            created["id"].as_str().unwrap_or_default().to_owned()
        }

        async fn put_secret(&self, name: &str, value: &str) {
            let path = format!(
                "/api/v1/workspaces/{}/projects/{}/secrets/{name}",
                self.workspace, self.project
            );
            self.admin.client.put(&path, &json!({ "value": value })).await.expect(StatusCode::OK);
        }

        fn tests_path(&self, script: &str) -> String {
            format!("{}/{script}/tests", self.base())
        }

        fn test_path(&self) -> String {
            format!("{}/test", self.base())
        }

        async fn token(&self, level: &str) -> String {
            let path = format!("/api/v1/workspaces/{}/tokens", self.workspace);
            let body = json!({ "name": "ci", "level": level, "expires_in": "1d" });
            let created = self.admin.client.post(&path, &body).await;
            created.expect(StatusCode::CREATED);
            created["secret"].as_str().unwrap_or_default().to_owned()
        }
    }

    fn case(name: &str, input: &Value) -> Value {
        json!({ "name": name, "input": input })
    }

    fn outcomes(results: &Value) -> Vec<String> {
        results["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|result| result["outcome"].as_str().unwrap().to_owned())
            .collect()
    }

    #[tokio::test]
    async fn cases_are_saved_listed_and_replaced_as_a_whole() {
        let f = fixture().await;
        let script = f.create("stest.check", "export default () => ({ ok: true })").await;
        let path = f.tests_path(&script);
        let none = f.member.client.get(&path).await;
        none.expect(StatusCode::OK);
        assert_eq!(none["items"], json!([]));

        let cases = json!([
            case("plain", &json!({ "n": 1 })),
            {
                "name": "exact", "input": { "n": 2 }, "logs_contain": "hi",
                "expect": { "kind": "output", "output": { "ok": true } },
                "fetch_reply": { "status": 201, "body": "made" },
            },
        ]);
        let saved = f.admin.client.put(&path, &json!({ "cases": cases })).await;
        saved.expect(StatusCode::OK);
        let listed = f.member.client.get(&path).await;
        assert_eq!(listed["items"][0]["expect"], json!({ "kind": "any" }), "the default is filled");
        assert_eq!(listed["items"][1]["fetch_reply"], json!({ "status": 201, "body": "made" }));

        f.admin
            .client
            .put(&path, &json!({ "cases": [case("only", &json!(null))] }))
            .await
            .expect(StatusCode::OK);
        assert_eq!(f.member.client.get(&path).await["items"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn the_list_of_cases_is_validated() {
        let f = fixture().await;
        let script = f.create("stest.check", "export default () => ({ ok: true })").await;
        let path = f.tests_path(&script);
        let put = |cases: Value| {
            let client = f.admin.client.clone();
            let path = path.clone();
            async move { client.put(&path, &json!({ "cases": cases })).await }
        };

        let many: Vec<_> = (0..21).map(|i| case(&format!("c{i}"), &json!({}))).collect();
        put(json!(many)).await.expect(StatusCode::UNPROCESSABLE_ENTITY);
        put(json!(many[..20])).await.expect(StatusCode::OK);
        let big = json!([case("big", &json!({ "text": "x".repeat(256 << 10) }))]);
        put(big).await.expect(StatusCode::UNPROCESSABLE_ENTITY);
        put(json!([case("a", &json!({})), case("A", &json!({}))]))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        put(json!([case(" ", &json!({}))])).await.expect(StatusCode::UNPROCESSABLE_ENTITY);
        put(json!([{ "name": "x", "input": {}, "fetch_reply": { "status": 42 } }]))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        let unknown = put(json!([{ "name": "x", "input": {}, "extra": 1 }])).await;
        unknown.expect(StatusCode::UNPROCESSABLE_ENTITY);

        let async_script = f.create("stest.happened", "export default () => 1").await;
        let expecting = json!([{
            "name": "x", "input": {}, "expect": { "kind": "output", "output": 1 },
        }]);
        let refused =
            f.admin.client.put(&f.tests_path(&async_script), &json!({ "cases": expecting })).await;
        refused.expect(StatusCode::UNPROCESSABLE_ENTITY);
        assert!(refused.body.to_string().contains("cases[0].expect"), "{}", refused.body);
    }

    #[tokio::test]
    async fn a_run_reports_pass_fail_and_error_per_case() {
        let f = fixture().await;
        let source = "export default (input, ctx) => {
            ctx.log('saw ' + input.n);
            if (input.n === 3) throw new Error('boom');
            if (input.n === 4) return { nope: 1 };
            return { ok: input.n === 1 };
        }";
        let script = f.create("stest.check", source).await;
        let exact = |name: &str, n: i64, ok: bool| {
            json!({
                "name": name, "input": { "n": n }, "logs_contain": format!("saw {n}"),
                "expect": { "kind": "output", "output": { "ok": ok } },
            })
        };
        let cases = json!([
            exact("passes", 1, true),
            exact("fails", 1, false),
            exact("throws", 3, true),
            exact("bad shape", 4, true),
            { "name": "log misses", "input": { "n": 1 }, "logs_contain": "absent" },
        ]);
        f.admin
            .client
            .put(&f.tests_path(&script), &json!({ "cases": cases }))
            .await
            .expect(StatusCode::OK);

        let run = f.admin.client.post(&f.test_path(), &json!({ "script_id": script })).await;
        run.expect(StatusCode::OK);
        assert_eq!(outcomes(&run.body), ["pass", "fail", "error", "error", "fail"]);
        assert!(run["results"][2]["error"].as_str().unwrap().contains("boom"));
        assert!(run["results"][3]["error"].as_str().unwrap().contains("ok field"));
        insta::assert_json_snapshot!(run.body, { ".results[].duration_ms" => "[ms]" });
    }

    #[tokio::test]
    async fn unsaved_source_and_cases_run_without_changing_the_script() {
        let f = fixture().await;
        let script = f.create("stest.check", "export default () => ({ ok: false })").await;
        let draft = "export default () => ({ ok: true })";
        let cases = json!([{
            "name": "draft", "input": {}, "expect": { "kind": "output", "output": { "ok": true } },
        }]);
        let on_saved = f
            .admin
            .client
            .post(&f.test_path(), &json!({ "script_id": script, "cases": cases }))
            .await;
        on_saved.expect(StatusCode::OK);
        assert_eq!(outcomes(&on_saved.body), ["fail"], "the saved source answers false");
        let on_draft = f
            .admin
            .client
            .post(&f.test_path(), &json!({ "script_id": script, "source": draft, "cases": cases }))
            .await;
        assert_eq!(outcomes(&on_draft.body), ["pass"]);

        let ad_hoc = f
            .admin
            .client
            .post(
                &f.test_path(),
                &json!({ "hook": "stest.check", "source": draft, "cases": cases }),
            )
            .await;
        ad_hoc.expect(StatusCode::OK);
        assert_eq!(outcomes(&ad_hoc.body), ["pass"]);
        assert_eq!(ad_hoc["hook"], "stest.check");

        let saved = f.member.client.get(&format!("{}/{script}", f.base())).await;
        assert_eq!(
            saved["source"], "export default () => ({ ok: false })",
            "the script is unchanged"
        );
        assert_eq!(f.member.client.get(&f.tests_path(&script)).await["items"], json!([]));
        let runs = f.member.client.get(&format!("{}/{script}/runs", f.base())).await;
        assert_eq!(runs["items"], json!([]), "a test run records nothing");

        for refused in [
            json!({}),
            json!({ "hook": "stest.check", "source": draft }),
            json!({ "hook": "nope", "source": draft, "cases": [] }),
            json!({ "script_id": script, "hook": "stest.happened" }),
            json!({ "hook": "stest.check", "source": "export default 5", "cases": [] }),
            json!({ "hook": "stest.check", "source": " ", "cases": [] }),
        ] {
            let got = f.admin.client.post(&f.test_path(), &refused).await;
            got.expect(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let missing = json!({ "script_id": "00000000-0000-7000-8000-000000000000" });
        f.admin.client.post(&f.test_path(), &missing).await.expect(StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn fetch_is_stubbed_and_recorded_and_nothing_is_sent() {
        let f = fixture().await;
        let source = "export default async (input, ctx) => {
            const res = await ctx.fetch('https://hooks.example.com/notify', {
                method: 'POST',
                headers: { authorization: 'Bearer ' + ctx.secrets.API_TOKEN },
                body: JSON.stringify({ n: input.n }),
            });
            ctx.log('status ' + res.status + ' ' + await res.text());
        }";
        f.put_secret("API_TOKEN", "real-token-value").await;
        let cases = json!([
            case("default reply", &json!({ "n": 1 })),
            {
                "name": "teapot", "input": { "n": 2 }, "logs_contain": "status 418 short",
                "fetch_reply": { "status": 418, "body": "short" },
            },
        ]);
        let run = f
            .admin
            .client
            .post(
                &f.test_path(),
                &json!({ "hook": "stest.happened", "source": source, "cases": cases }),
            )
            .await;
        run.expect(StatusCode::OK);
        assert_eq!(outcomes(&run.body), ["pass", "pass"], "{}", run.body);
        let calls = &run["results"][1]["fetch_calls"];
        assert_eq!(calls.as_array().unwrap().len(), 1, "calls are kept per case");
        assert_eq!(calls[0]["method"], "POST");
        assert_eq!(calls[0]["url"], "https://hooks.example.com/notify");
        assert_eq!(calls[0]["body"], "{\"n\":2}");
        assert_eq!(calls[0]["headers"]["authorization"], "Bearer <API_TOKEN>");
        assert_eq!(run["results"][0]["fetch_calls"][0]["body"], "{\"n\":1}");
        assert!(f.http.requests().is_empty(), "the platform's client saw nothing");
    }

    #[tokio::test]
    async fn secrets_show_as_placeholders_and_real_values_never_leave() {
        let f = fixture().await;
        f.put_secret("API_TOKEN", "real-token-value").await;
        let source = "export default (input, ctx) => {
            ctx.log('token ' + ctx.secrets.API_TOKEN);
            return { ok: true, token: ctx.secrets.API_TOKEN, has: Object.keys(ctx.secrets) };
        }";
        let run = f
            .admin
            .client
            .post(
                &f.test_path(),
                &json!({ "hook": "stest.check", "source": source, "cases": [case("c", &json!({}))] }),
            )
            .await;
        run.expect(StatusCode::OK);
        assert_eq!(outcomes(&run.body), ["pass"], "{}", run.body);
        assert!(!run.body.to_string().contains("real-token-value"), "{}", run.body);
        assert_eq!(run["results"][0]["output"]["has"], json!(["API_TOKEN"]), "names are real");

        let with_url = json!({
            "name": "url", "input": {}, "secrets": { "API_TOKEN": "https://hooks.example.com/x" },
        });
        let overridden = f
            .admin
            .client
            .post(
                &f.test_path(),
                &json!({ "hook": "stest.check", "source": source, "cases": [with_url] }),
            )
            .await;
        assert_eq!(outcomes(&overridden.body), ["pass"], "{}", overridden.body);
        assert!(!overridden.body.to_string().contains("real-token-value"));
        assert_eq!(
            overridden["results"][0]["output"]["token"], "[secret:API_TOKEN]",
            "a test value is redacted like a real one"
        );

        let reader = "export default (i, ctx) => ({ ok: true, name: typeof ctx.secrets.MISSING })";
        let missing = f
            .admin
            .client
            .post(
                &f.test_path(),
                &json!({ "hook": "stest.check", "source": reader, "cases": [case("c", &json!({}))] }),
            )
            .await;
        assert_eq!(outcomes(&missing.body), ["pass"]);
    }

    #[tokio::test]
    async fn running_tests_needs_write_access() {
        let f = fixture().await;
        let script = f.create("stest.check", "export default () => ({ ok: true })").await;
        let body = json!({ "script_id": script });
        let read = f.app.with_token(&f.token("read").await);
        read.post(&f.test_path(), &body).await.expect(StatusCode::FORBIDDEN);
        read.get(&f.tests_path(&script)).await.expect(StatusCode::OK);
        read.put(&f.tests_path(&script), &json!({ "cases": [] }))
            .await
            .expect(StatusCode::FORBIDDEN);
        let write = f.app.with_token(&f.token("write").await);
        write.post(&f.test_path(), &body).await.expect(StatusCode::OK);
        let outsider = f.app.seed_user("outsider@example.com").await;
        let outsider = f.app.seed_session(outsider.id).await;
        outsider.client.post(&f.test_path(), &body).await.expect(StatusCode::NOT_FOUND);
        outsider.client.get(&f.tests_path(&script)).await.expect(StatusCode::NOT_FOUND);
        f.member.client.get(&f.tests_path(&script)).await.expect(StatusCode::OK);
    }

    #[tokio::test]
    async fn deleting_a_script_deletes_its_cases() {
        let f = fixture().await;
        let script = f.create("stest.check", "export default () => ({ ok: true })").await;
        let path = f.tests_path(&script);
        f.admin
            .client
            .put(&path, &json!({ "cases": [case("kept", &json!({}))] }))
            .await
            .expect(StatusCode::OK);
        f.admin
            .client
            .delete(&format!("{}/{script}", f.base()))
            .await
            .expect(StatusCode::NO_CONTENT);
        f.admin.client.get(&path).await.expect(StatusCode::NOT_FOUND);
        f.admin.client.put(&path, &json!({ "cases": [] })).await.expect(StatusCode::NOT_FOUND);
        let recreated = f.create("stest.check", "export default () => ({ ok: true })").await;
        let list = f.admin.client.get(&f.tests_path(&recreated)).await;
        assert_eq!(list["items"], json!([]), "a new script starts without cases");
    }
}
