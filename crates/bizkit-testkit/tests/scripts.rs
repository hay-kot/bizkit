//! The scripts module: operations, the sync and async runner, and run records.

#[cfg(test)]
mod scripts {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Duration;

    use async_trait::async_trait;
    use bizkit_core::db::{ProjectScope, WorkspaceScope};
    use bizkit_core::egress::{HttpClient, RecordingHttp};
    use bizkit_core::hooks::{
        Caps, HookKind, HookPoint, HookResult, HookSource, HookTarget, OnFailure, RunStatus,
        TargetEntity, TargetKind, TargetResolver,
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
                    let canonical = id.to_lowercase();
                    things.get(&canonical).map(|project_id| TargetEntity {
                        id: canonical.clone(),
                        project_id: *project_id,
                    })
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
            "Hook points for the scripts tests"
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
        things: Things,
        workspace: WorkspaceId,
        project: ProjectId,
        admin: SignedIn,
        member: SignedIn,
    }

    async fn fixture() -> Fixture {
        let http = Arc::new(RecordingHttp::new());
        let things = Things::default();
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
        let admin = app.seed_session(admin_user.id).await;
        let member = app.seed_session(member_user.id).await;
        Fixture { app, http, things, workspace, project, admin, member }
    }

    const OK_SCRIPT: &str = "export default function (input, ctx) { return { ok: true } }";

    impl Fixture {
        fn base(&self) -> String {
            format!("/api/v1/workspaces/{}/projects/{}/scripts", self.workspace, self.project)
        }

        fn add_thing(&self, id: &str) {
            self.things
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id.to_owned(), self.project);
        }

        /// The body of a script on `stest.check` or `stest.happened` for a thing.
        fn thing_script(hook: &str, thing: &str, source: &str) -> Value {
            json!({
                "target_kind": "stest.thing", "target_id": thing, "hook": hook,
                "name": format!("{hook} on {thing}"), "source": source,
            })
        }

        /// The body of a script on `test.event`, whose thing is the project.
        fn event_script(&self, name: &str, source: &str) -> Value {
            json!({
                "target_kind": "test.thing", "target_id": self.project.to_string(),
                "hook": "test.event", "name": name, "source": source,
            })
        }

        async fn create(&self, body: Value) -> Value {
            let created = self.admin.client.post(&self.base(), &body).await;
            created.expect(StatusCode::CREATED);
            created.body
        }

        fn scope(&self) -> ProjectScope {
            ProjectScope::for_tests(self.workspace, self.project)
        }

        async fn put_secret(&self, name: &str, value: &str) {
            let path = format!(
                "/api/v1/workspaces/{}/projects/{}/secrets/{name}",
                self.workspace, self.project
            );
            self.admin.client.put(&path, &json!({ "value": value })).await.expect(StatusCode::OK);
        }

        async fn fire(&self, payload: Value) {
            let path = format!(
                "/__test/hooks/workspaces/{}/projects/{}/fire",
                self.workspace, self.project
            );
            self.app
                .client()
                .send_unchecked(http::Method::POST, &path, Some(&payload))
                .await
                .expect(StatusCode::NO_CONTENT);
        }

        async fn publish_thing(&self, entity: &str) {
            let platform = self.app.platform();
            let event = ThingHappened { scope: self.scope(), entity: entity.to_owned() };
            let mut tx = platform.db().write().await.unwrap();
            platform.bus().publish(&mut tx, &event).await.unwrap();
            tx.commit().await.unwrap();
        }

        async fn runs(&self, script: &Value) -> Vec<Value> {
            let path = format!("{}/{}/runs", self.base(), script["id"].as_str().unwrap());
            let got = self.admin.client.get(&path).await;
            got.expect(StatusCode::OK);
            got["items"].as_array().unwrap().clone()
        }

        async fn jobs(&self, status: &str) -> i64 {
            sqlx::query_scalar(
                "SELECT count(*) FROM jobs WHERE kind = 'scripts.run' AND status = ?",
            )
            .bind(status)
            .fetch_one(self.app.platform().db().read())
            .await
            .unwrap()
        }

        async fn sync_call(&self, entity: &str) -> HookResult {
            let target = HookTarget { scope: self.scope(), entity: entity.to_owned() };
            self.app.platform().call_sync_hook("stest.check", target, &json!({ "n": 2 })).await
        }

        /// Sync runs are recorded by a background task; wait for `count` rows.
        async fn wait_for_runs(&self, script: &Value, count: usize) -> Vec<Value> {
            for _ in 0..200 {
                let runs = self.runs(script).await;
                if runs.len() >= count {
                    return runs;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("the run records never reached {count}");
        }
    }

    fn event_owner(f: &Fixture) -> String {
        f.project.to_string()
    }

    fn list_path(f: &Fixture, kind: &str, id: &str) -> String {
        format!("{}?target_kind={kind}&target_id={id}", f.base())
    }

    #[tokio::test]
    async fn hooks_describe_what_scripts_can_run_on() {
        let f = fixture().await;
        let hooks = f.member.client.get(&format!("{}/hooks", f.base())).await;
        hooks.expect(StatusCode::OK);
        let items = hooks["items"].as_array().unwrap();
        let by_id = |id: &str| items.iter().find(|item| item["id"] == id).unwrap().clone();
        let check = by_id("stest.check");
        assert_eq!(check["kind"], "sync");
        assert_eq!(check["budget_ms"], 50);
        assert_eq!(check["on_failure"], "closed");
        assert_eq!(check["caps"], json!({ "secrets": true, "fetch": false }));
        assert_eq!(
            check["target"],
            json!({ "id": "stest.thing", "noun": "thing", "plural": "things" })
        );
        assert_eq!(check["sample"], json!({ "n": 1 }));
        let event = by_id("test.event");
        assert_eq!(event["kind"], "async");
        assert!(event["budget_ms"].is_null());
        assert_eq!(event["target"]["id"], "test.thing");
        assert!(event["on_failure"].is_null(), "async points retry");

        let things =
            f.member.client.get(&format!("{}/hooks?target_kind=stest.thing", f.base())).await;
        things.expect(StatusCode::OK);
        let ids: Vec<_> =
            things["items"].as_array().unwrap().iter().map(|item| item["id"].clone()).collect();
        assert_eq!(ids, [json!("stest.check"), json!("stest.happened")], "only the kind's points");
        let none = f.member.client.get(&format!("{}/hooks?target_kind=nope.kind", f.base())).await;
        assert_eq!(none["items"], json!([]));
    }

    #[tokio::test]
    async fn scripts_are_created_read_changed_and_deleted() {
        let f = fixture().await;
        let script = f.create(f.event_script(" Notify ", OK_SCRIPT)).await;
        assert_eq!(script["name"], "Notify");
        assert_eq!(script["enabled"], true);
        assert_eq!(script["target_kind"], "test.thing");
        assert_eq!(script["target_id"], event_owner(&f));
        assert_eq!(script.get("targets"), None);
        let path = format!("{}/{}", f.base(), script["id"].as_str().unwrap());

        let got = f.member.client.get(&path).await;
        got.expect(StatusCode::OK);
        assert_eq!(got["source"], OK_SCRIPT);
        let list = f.member.client.get(&list_path(&f, "test.thing", &event_owner(&f))).await;
        assert_eq!(list["items"].as_array().unwrap().len(), 1);
        assert!(list["items"][0].get("source").is_none(), "lists leave the source out");
        let other = f.member.client.get(&list_path(&f, "stest.thing", &event_owner(&f))).await;
        assert_eq!(other["items"], json!([]), "another owner has none");
        f.member.client.get(&f.base()).await.expect(StatusCode::UNPROCESSABLE_ENTITY);

        let changed = f
            .admin
            .client
            .patch(
                &path,
                &json!({ "name": "Renamed", "enabled": false, "source": "export default () => 2" }),
            )
            .await;
        changed.expect(StatusCode::OK);
        assert_eq!(changed["name"], "Renamed");
        assert_eq!(changed["enabled"], false);
        assert_eq!(changed["source"], "export default () => 2");
        assert_eq!(changed["hook"], "test.event");

        for fixed in [
            json!({ "hook": "stest.check" }),
            json!({ "target_kind": "stest.thing" }),
            json!({ "target_id": "thing-1" }),
        ] {
            f.admin.client.patch(&path, &fixed).await.expect(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let after = f.admin.client.get(&path).await;
        assert_eq!(
            (&after["hook"], &after["target_kind"], &after["target_id"]),
            (&json!("test.event"), &json!("test.thing"), &json!(event_owner(&f))),
            "the owner and hook stay"
        );

        let outsider = f.app.seed_user("outsider@example.com").await;
        let outsider = f.app.seed_session(outsider.id).await;
        outsider.client.get(&path).await.expect(StatusCode::NOT_FOUND);
        outsider.client.delete(&path).await.expect(StatusCode::NOT_FOUND);
        f.admin.client.delete(&path).await.expect(StatusCode::NO_CONTENT);
        f.admin.client.get(&path).await.expect(StatusCode::NOT_FOUND);
        f.admin.client.delete(&path).await.expect(StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn invalid_scripts_are_refused_with_the_reason() {
        let f = fixture().await;
        f.add_thing("thing-1");
        let base = f.base();
        let post = |body: Value| {
            let client = f.admin.client.clone();
            let base = base.clone();
            async move { client.post(&base, &body).await }
        };
        let problem = |response: &bizkit_testkit::ApiResponse, field: &str| {
            response.expect(StatusCode::UNPROCESSABLE_ENTITY);
            response.body["error"]["fields"][field][0].as_str().unwrap().to_owned()
        };
        let check = |source: &str| Fixture::thing_script("stest.check", "thing-1", source);
        let with = |mut body: Value, field: &str, value: Value| {
            body[field] = value;
            body
        };

        let unknown = post(with(check(OK_SCRIPT), "hook", json!("nope.point"))).await;
        assert!(problem(&unknown, "hook").contains("unknown hook point"));
        let no_default = post(check("export const a = 1")).await;
        assert!(problem(&no_default, "source").contains("default"), "{}", no_default.text);
        let syntax = post(check("export default (")).await;
        problem(&syntax, "source");
        let blank = post(with(check(" "), "name", json!(" "))).await;
        problem(&blank, "name");
        problem(&blank, "source");
        let big = post(check(&"a".repeat(65 * 1024))).await;
        assert!(problem(&big, "source").contains("64 KiB"));

        let wrong_kind = post(with(check(OK_SCRIPT), "target_kind", json!("test.thing"))).await;
        assert!(problem(&wrong_kind, "target_kind").contains("belongs to stest.thing"));
        let missing = post(with(check(OK_SCRIPT), "target_id", json!("thing-9"))).await;
        assert!(problem(&missing, "target_id").contains("thing-9"));
        let other_project = f.app.seed_project(f.workspace, "other").await;
        f.things.lock().unwrap().insert("thing-2".to_owned(), other_project);
        let elsewhere = post(with(check(OK_SCRIPT), "target_id", json!("thing-2"))).await;
        assert!(problem(&elsewhere, "target_id").contains("thing-2"), "another project's item");
        let old_shape = post(with(check(OK_SCRIPT), "targets", json!(["*"]))).await;
        old_shape.expect(StatusCode::UNPROCESSABLE_ENTITY);

        let spelled = f.create(with(check(OK_SCRIPT), "target_id", json!("THING-1"))).await;
        assert_eq!(spelled["target_id"], "thing-1", "the canonical ID");
        assert_eq!(f.runs(&spelled).await, Vec::<Value>::new());
        let unnamed = f
            .create(json!({
                "target_kind": "stest.thing", "target_id": "thing-1", "hook": "stest.happened",
                "source": OK_SCRIPT,
            }))
            .await;
        assert_eq!(unnamed["name"], "stest.happened", "the hook point names it");
    }

    #[tokio::test]
    async fn an_item_has_one_script_per_hook_point() {
        let f = fixture().await;
        f.add_thing("thing-1");
        f.add_thing("thing-2");
        let first = f.create(Fixture::thing_script("stest.check", "thing-1", OK_SCRIPT)).await;

        let again = f
            .admin
            .client
            .post(&f.base(), &Fixture::thing_script("stest.check", "thing-1", OK_SCRIPT))
            .await;
        again.expect(StatusCode::CONFLICT);
        let same_spelled = f
            .admin
            .client
            .post(&f.base(), &Fixture::thing_script("stest.check", "THING-1", OK_SCRIPT))
            .await;
        same_spelled.expect(StatusCode::CONFLICT);
        f.create(Fixture::thing_script("stest.happened", "thing-1", OK_SCRIPT)).await;
        f.create(Fixture::thing_script("stest.check", "thing-2", OK_SCRIPT)).await;

        let listed = f.admin.client.get(&list_path(&f, "stest.thing", "thing-1")).await;
        let hooks: Vec<_> =
            listed["items"].as_array().unwrap().iter().map(|item| item["hook"].clone()).collect();
        assert_eq!(hooks, [json!("stest.check"), json!("stest.happened")], "only this item's");
        let other = f.admin.client.get(&list_path(&f, "stest.thing", "thing-2")).await;
        assert_eq!(other["items"].as_array().unwrap().len(), 1);

        let first_path = format!("{}/{}", f.base(), first["id"].as_str().unwrap());
        f.admin
            .client
            .patch(&first_path, &json!({ "enabled": false }))
            .await
            .expect(StatusCode::OK);
        f.admin
            .client
            .post(&f.base(), &Fixture::thing_script("stest.check", "thing-1", OK_SCRIPT))
            .await
            .expect(StatusCode::CONFLICT);
        f.admin.client.delete(&first_path).await.expect(StatusCode::NO_CONTENT);
        f.create(Fixture::thing_script("stest.check", "thing-1", OK_SCRIPT)).await;
    }

    #[tokio::test]
    async fn turning_the_feature_off_hides_the_operations_and_queues_nothing() {
        let f = fixture().await;
        f.add_thing("thing-1");
        f.create(f.event_script("Notify", OK_SCRIPT)).await;
        f.create(Fixture::thing_script("stest.check", "thing-1", OK_SCRIPT)).await;
        assert!(matches!(f.sync_call("thing-1").await, HookResult::Returned(_)), "on first");
        f.app.seed_disabled_feature(f.workspace, "scripts").await;
        f.admin
            .client
            .get(&list_path(&f, "test.thing", &event_owner(&f)))
            .await
            .expect(StatusCode::FORBIDDEN);
        f.admin
            .client
            .post(&f.base(), &f.event_script("x", OK_SCRIPT))
            .await
            .expect(StatusCode::FORBIDDEN);
        f.fire(json!({})).await;
        assert_eq!(f.jobs("queued").await, 0, "no job while the feature is off");
        assert_eq!(f.sync_call("thing-1").await, HookResult::Continue, "no sync script either");
    }

    #[tokio::test]
    async fn an_event_runs_the_script_with_secrets_and_fetch() {
        let f = fixture().await;
        f.put_secret("DISCORD_TOKEN", "s3cr3t-token-value").await;
        let source = "export default async function (input, ctx) {
            const res = await ctx.fetch('https://discord.test/api/webhooks/1', {
                method: 'POST',
                json: { content: input.hello, token: ctx.secrets.DISCORD_TOKEN },
            });
            ctx.log('sent with ' + ctx.secrets.DISCORD_TOKEN);
            return { status: res.status, echoed: ctx.secrets.DISCORD_TOKEN };
        }";
        let script = f.create(f.event_script("Discord", source)).await;

        f.fire(json!({ "hello": "hi there" })).await;
        assert_eq!(f.jobs("queued").await, 1);
        let stats = f.app.run_jobs().await;
        assert_eq!((stats.done, stats.retried, stats.dead), (1, 0, 0));

        let requests = f.http.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].url, "https://discord.test/api/webhooks/1");
        let sent: Value = serde_json::from_slice(&requests[0].body).unwrap();
        assert_eq!(sent, json!({ "content": "hi there", "token": "s3cr3t-token-value" }));

        let runs = f.runs(&script).await;
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0]["status"], "ok");
        assert_eq!(runs[0]["cause"], "event");
        assert_eq!(runs[0]["attempt"], 1);
        let path = format!(
            "{}/{}/runs/{}",
            f.base(),
            script["id"].as_str().unwrap(),
            runs[0]["id"].as_str().unwrap()
        );
        let run = f.member.client.get(&path).await;
        run.expect(StatusCode::OK);
        assert_eq!(run["logs"], json!(["sent with [secret:DISCORD_TOKEN]"]));
        assert_eq!(run["output"], json!({ "status": 200, "echoed": "[secret:DISCORD_TOKEN]" }));
        assert!(!run.text.contains("s3cr3t-token-value"), "the stored run holds no secret value");
    }

    #[tokio::test]
    async fn a_failing_script_retries_three_times_then_the_job_is_dead() {
        let f = fixture().await;
        f.put_secret("KEY", "leaky-value-1").await;
        let script = f
            .create(f.event_script(
                "Broken",
                "export default (input, ctx) => { throw new Error('boom ' + ctx.secrets.KEY) }",
            ))
            .await;
        f.fire(json!({})).await;
        for round in 1..=3 {
            let stats = f.app.run_jobs().await;
            assert_eq!(stats.retried + stats.dead, 1, "attempt {round} fails");
            f.app.clock.advance(Duration::from_mins(5));
        }
        assert_eq!(f.jobs("dead").await, 1);
        assert_eq!(f.app.run_jobs().await.done, 0, "nothing left to run");

        let runs = f.runs(&script).await;
        let attempts: Vec<_> = runs.iter().map(|run| run["attempt"].as_i64().unwrap()).collect();
        assert_eq!(attempts, [3, 2, 1], "each attempt records its own run, newest first");
        assert!(runs.iter().all(|run| run["status"] == "error"));
        let error = runs[0]["error"].as_str().unwrap();
        assert!(error.contains("boom [secret:KEY]") && !error.contains("leaky-value-1"), "{error}");
        let last_error: String =
            sqlx::query_scalar("SELECT last_error FROM jobs WHERE kind = 'scripts.run'")
                .fetch_one(f.app.platform().db().read())
                .await
                .unwrap();
        assert!(
            last_error.contains("boom") && !last_error.contains("leaky-value-1"),
            "{last_error}"
        );
    }

    #[tokio::test]
    async fn a_script_deleted_or_disabled_after_the_event_is_skipped() {
        let f = fixture().await;
        f.add_thing("thing-1");
        f.add_thing("thing-2");
        let fetching = "export default (i, ctx) => ctx.fetch('https://example.com/')";
        let deleted = f.create(Fixture::thing_script("stest.happened", "thing-1", fetching)).await;
        let disabled = f.create(Fixture::thing_script("stest.happened", "thing-2", fetching)).await;
        f.publish_thing("thing-1").await;
        f.publish_thing("thing-2").await;
        assert_eq!(f.jobs("queued").await, 2);
        let url = |script: &Value| format!("{}/{}", f.base(), script["id"].as_str().unwrap());
        f.admin.client.delete(&url(&deleted)).await.expect(StatusCode::NO_CONTENT);
        f.admin
            .client
            .patch(&url(&disabled), &json!({ "enabled": false }))
            .await
            .expect(StatusCode::OK);

        let stats = f.app.run_jobs().await;
        assert_eq!((stats.done, stats.retried, stats.dead), (2, 0, 0), "both jobs end quietly");
        assert!(f.http.requests().is_empty(), "neither script ran");
        assert_eq!(f.runs(&disabled).await, Vec::<Value>::new());
    }

    #[tokio::test]
    async fn an_event_runs_only_the_script_of_its_item() {
        let f = fixture().await;
        f.add_thing("thing-1");
        f.add_thing("thing-2");
        let source = "export default (input) => ({ entity: input.entity })";
        let one = f.create(Fixture::thing_script("stest.happened", "thing-1", source)).await;
        let two = f.create(Fixture::thing_script("stest.happened", "thing-2", source)).await;
        f.add_thing("thing-3");

        f.publish_thing("thing-1").await;
        assert_eq!(f.jobs("queued").await, 1, "One only");
        f.app.run_jobs().await;
        assert_eq!(f.runs(&one).await.len(), 1);
        assert_eq!(f.runs(&two).await, Vec::<Value>::new());
        f.publish_thing("thing-3").await;
        assert_eq!(f.jobs("queued").await, 0, "an item without a script queues nothing");
    }

    #[tokio::test]
    async fn the_scripts_list_carries_each_scripts_newest_run() {
        let f = fixture().await;
        f.add_thing("thing-1");
        let source = "export default (input) => ({ entity: input.entity })";
        let happened = f.create(Fixture::thing_script("stest.happened", "thing-1", source)).await;
        f.create(Fixture::thing_script("stest.check", "thing-1", OK_SCRIPT)).await;
        let path = list_path(&f, "stest.thing", "thing-1");
        let before = f.member.client.get(&path).await;
        before.expect(StatusCode::OK);
        assert!(before["items"].as_array().unwrap().iter().all(|s| s["last_run"].is_null()));

        for _ in 0..2 {
            f.publish_thing("thing-1").await;
            f.app.run_jobs().await;
            f.app.clock.advance(Duration::from_secs(1));
        }
        let runs = f.runs(&happened).await;
        assert_eq!(runs.len(), 2);
        let listed = f.member.client.get(&path).await;
        let items = listed["items"].as_array().unwrap();
        let by_hook = |hook: &str| items.iter().find(|s| s["hook"] == hook).unwrap();
        assert_eq!(by_hook("stest.happened")["last_run"], runs[0], "the newest run");
        assert!(by_hook("stest.check")["last_run"].is_null(), "no runs yet");
    }

    #[tokio::test]
    async fn deleting_the_owner_deletes_its_scripts_and_runs() {
        let f = fixture().await;
        f.add_thing("thing-1");
        f.add_thing("thing-2");
        let source = "export default (input) => ({ ok: true, entity: input.entity })";
        let gone = f.create(Fixture::thing_script("stest.happened", "thing-1", source)).await;
        f.create(Fixture::thing_script("stest.check", "thing-1", OK_SCRIPT)).await;
        let kept = f.create(Fixture::thing_script("stest.happened", "thing-2", source)).await;
        f.publish_thing("thing-1").await;
        f.publish_thing("thing-2").await;
        f.app.run_jobs().await;
        assert_eq!(f.runs(&gone).await.len(), 1);

        let platform = f.app.platform();
        let mut tx = platform.db().write().await.unwrap();
        platform.hook_target_deleted(&mut tx, &THING, &f.scope(), "thing-1").await.unwrap();
        tx.commit().await.unwrap();

        let left = f.admin.client.get(&list_path(&f, "stest.thing", "thing-1")).await;
        assert_eq!(left["items"], json!([]));
        f.admin
            .client
            .get(&format!("{}/{}", f.base(), gone["id"].as_str().unwrap()))
            .await
            .expect(StatusCode::NOT_FOUND);
        let runs: i64 = sqlx::query_scalar("SELECT count(*) FROM script_runs")
            .fetch_one(platform.db().read())
            .await
            .unwrap();
        assert_eq!(runs, 1, "only the other item's run is left");
        assert_eq!(f.runs(&kept).await.len(), 1);
    }

    #[tokio::test]
    async fn a_secret_that_does_not_open_fails_only_the_scripts_that_read_it() {
        let f = fixture().await;
        f.put_secret("API_TOKEN", "value-one").await;
        let mut tx = f.app.platform().db().write().await.unwrap();
        sqlx::query("UPDATE project_secrets SET name = 'MOVED'").execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
        f.add_thing("thing-1");
        f.add_thing("thing-2");
        let quiet = f.create(Fixture::thing_script("stest.happened", "thing-1", OK_SCRIPT)).await;
        let reader = f
            .create(Fixture::thing_script(
                "stest.happened",
                "thing-2",
                "export default (i, ctx) => ctx.secrets.MOVED",
            ))
            .await;
        f.publish_thing("thing-1").await;
        f.publish_thing("thing-2").await;
        let stats = f.app.run_jobs().await;
        assert_eq!((stats.done, stats.retried), (1, 1));
        assert_eq!(f.runs(&quiet).await[0]["status"], "ok");
        assert_eq!(f.runs(&reader).await[0]["status"], "error");
    }

    #[tokio::test]
    async fn sync_scripts_answer_requests_and_are_recorded() {
        let f = fixture().await;
        f.add_thing("thing-1");
        f.put_secret("KEY", "sync-secret-1").await;
        let one = f
            .create(Fixture::thing_script(
                "stest.check",
                "thing-1",
                "export default () => ({ ok: true, who: 'one' })",
            ))
            .await;

        let result = f.sync_call("thing-1").await;
        assert_eq!(result, HookResult::Returned(json!({ "ok": true, "who": "one" })));
        assert_eq!(
            f.sync_call("thing-2").await,
            HookResult::Continue,
            "another item's script doesn't run"
        );
        let runs = f.wait_for_runs(&one, 1).await;
        assert_eq!(
            (runs[0]["cause"].as_str(), runs[0]["status"].as_str()),
            (Some("sync"), Some("ok"))
        );
        assert!(runs[0]["attempt"].is_null());

        let one_path = format!("{}/{}", f.base(), one["id"].as_str().unwrap());
        let patch = |source: &str| json!({ "source": source });
        f.admin
            .client
            .patch(&one_path, &patch("export default () => 5"))
            .await
            .expect(StatusCode::OK);
        let HookResult::Rejected { status, message } = f.sync_call("thing-1").await else {
            panic!("an invalid result is refused");
        };
        assert_eq!(status, RunStatus::InvalidOutput);
        assert!(message.contains("ok field"), "{message}");

        let throwing = "export default (i, ctx) => { throw new Error('bad ' + ctx.secrets.KEY) }";
        f.admin.client.patch(&one_path, &patch(throwing)).await.expect(StatusCode::OK);
        let HookResult::Rejected { status: thrown, message: thrown_message } =
            f.sync_call("thing-1").await
        else {
            panic!("a throwing script is refused");
        };
        assert_eq!(thrown, RunStatus::Error);
        assert!(
            thrown_message.contains("bad [secret:KEY]")
                && !thrown_message.contains("sync-secret-1"),
            "{thrown_message}"
        );
        let all_runs = f.wait_for_runs(&one, 3).await;
        let statuses: Vec<_> = all_runs.iter().map(|run| run["status"].as_str().unwrap()).collect();
        assert_eq!(statuses, ["error", "invalid_output", "ok"], "recorded in order, newest first");
        assert!(!all_runs[0]["error"].as_str().unwrap().contains("sync-secret-1"));

        f.admin.client.patch(&one_path, &json!({ "enabled": false })).await.expect(StatusCode::OK);
        assert_eq!(f.sync_call("thing-1").await, HookResult::Continue, "a disabled script");
        f.admin.client.patch(&one_path, &json!({ "enabled": true })).await.expect(StatusCode::OK);
        f.app.seed_disabled_feature(f.workspace, "scripts").await;
        assert_eq!(f.sync_call("thing-1").await, HookResult::Continue, "feature off");
    }

    #[tokio::test]
    async fn runs_list_newest_first_with_a_limit_and_get_has_the_details() {
        let f = fixture().await;
        let script = f
            .create(f.event_script(
                "Count",
                "export default (input) => { console.log('n', input.n); return { n: input.n } }",
            ))
            .await;
        for n in 0..3 {
            f.fire(json!({ "n": n })).await;
            f.app.run_jobs().await;
            f.app.clock.advance(Duration::from_secs(1));
        }
        let base = format!("{}/{}/runs", f.base(), script["id"].as_str().unwrap());
        let all = f.member.client.get(&base).await;
        all.expect(StatusCode::OK);
        assert_eq!(all["items"].as_array().unwrap().len(), 3);
        let newest = all["items"][0]["id"].as_str().unwrap();
        let two = f.member.client.get(&format!("{base}?limit=2")).await;
        assert_eq!(two["items"].as_array().unwrap().len(), 2);
        assert_eq!(two["items"][0]["id"], newest);
        f.member
            .client
            .get(&format!("{base}?limit=0"))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        f.member
            .client
            .get(&format!("{base}?limit=101"))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);

        let run = f.member.client.get(&format!("{base}/{newest}")).await;
        run.expect(StatusCode::OK);
        assert_eq!(run["output"], json!({ "n": 2 }));
        assert_eq!(run["logs"], json!(["n 2"]));
        assert_eq!(run["status"], "ok");
        let missing = format!("{base}/{}", bizkit_scripts::RunId::new());
        f.member.client.get(&missing).await.expect(StatusCode::NOT_FOUND);
        let unknown_script = format!("{}/{}/runs", f.base(), bizkit_scripts::ScriptId::new());
        f.member.client.get(&unknown_script).await.expect(StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn a_script_keeps_its_newest_hundred_runs() {
        let f = fixture().await;
        let script =
            f.create(f.event_script("Count", "export default (input) => ({ n: input.n })")).await;
        for n in 0..105 {
            f.fire(json!({ "n": n })).await;
            f.app.run_jobs().await;
            f.app.clock.advance(Duration::from_secs(1));
        }
        let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM script_runs")
            .fetch_one(f.app.platform().db().read())
            .await
            .unwrap();
        assert_eq!(stored, 100, "the oldest five are gone");
        let base = format!("{}/{}/runs", f.base(), script["id"].as_str().unwrap());
        let listed = f.member.client.get(&format!("{base}?limit=100")).await;
        let items = listed["items"].as_array().unwrap();
        assert_eq!(items.len(), 100);
        let output = |index: usize| {
            let id = items[index]["id"].as_str().unwrap().to_owned();
            let path = format!("{base}/{id}");
            let client = f.member.client.clone();
            async move { client.get(&path).await["output"]["n"].as_i64().unwrap() }
        };
        assert_eq!(output(0).await, 104, "newest");
        assert_eq!(output(99).await, 5, "oldest kept");
        let default = f.member.client.get(&base).await;
        assert_eq!(default["items"].as_array().unwrap().len(), 50, "50 by default");
    }
}
