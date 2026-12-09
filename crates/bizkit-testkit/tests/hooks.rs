//! Hook points: sync calls with a fake runner, and async fan-out inside the
//! publisher's transaction.

#[cfg(test)]
mod hooks {
    use std::sync::{Arc, Mutex, OnceLock, PoisonError};
    use std::time::{Duration, Instant};

    use async_trait::async_trait;
    use bizkit_core::db::{ProjectScope, WorkspaceScope, WriteTx};
    use bizkit_core::hooks::{
        Caps, HookKind, HookPoint, HookResult, HookRunner, HookSource, HookTarget, OnFailure,
        RunStatus, SyncOutcome, TargetEntity, TargetKind, TargetResolver, TestEventFired,
    };
    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use bizkit_core::jobs::{Enqueue, Event, Job, JobCtx, JobHandler};
    use bizkit_core::{Module, ModuleContext, Platform};
    use bizkit_testkit::TestApp;
    use futures::future::BoxFuture;
    use http::{Method, StatusCode};
    use serde::{Deserialize, Serialize};
    use serde_json::{Value, json};

    #[derive(Debug, Serialize, Deserialize)]
    struct Happened {
        scope: ProjectScope,
        entity: String,
    }

    impl Event for Happened {
        const NAME: &'static str = "hooktest.happened";
    }

    #[derive(Debug, Serialize, Deserialize)]
    struct Unrelated {
        n: u32,
    }

    impl Event for Unrelated {
        const NAME: &'static str = "hooktest.unrelated";
    }

    #[derive(Debug, Serialize, Deserialize)]
    struct RunScript {
        point: String,
        entity: String,
        event_json: String,
    }

    impl Job for RunScript {
        const KIND: &'static str = "hooktest.run";
    }

    /// What the fake runner did and what its job saw.
    #[derive(Debug, Default)]
    struct Inner {
        outcome: Mutex<Option<SyncOutcome>>,
        delay: Mutex<Duration>,
        sync_calls: Mutex<Vec<(String, String)>>,
        enqueued: Mutex<Vec<(String, String, String)>>,
        deleted: Mutex<Vec<(String, String)>>,
        ran: Mutex<Vec<(String, Option<Value>)>>,
        platform: OnceLock<Platform>,
    }

    #[derive(Debug, Clone, Default)]
    struct Fake(Arc<Inner>);

    fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[async_trait]
    impl HookRunner for Fake {
        async fn run_sync(
            &self,
            _platform: &Platform,
            point: &HookPoint,
            target: HookTarget,
            _input: &Value,
        ) -> SyncOutcome {
            locked(&self.0.sync_calls).push((point.id.to_owned(), target.entity));
            let delay = *locked(&self.0.delay);
            tokio::time::sleep(delay).await;
            locked(&self.0.outcome).clone().unwrap_or(SyncOutcome::NoScript)
        }

        fn enqueue<'a>(
            &'a self,
            tx: &'a mut WriteTx,
            point: &'a HookPoint,
            target: &'a HookTarget,
            event_json: &'a str,
        ) -> BoxFuture<'a, anyhow::Result<()>> {
            Box::pin(async move {
                locked(&self.0.enqueued).push((
                    point.id.to_owned(),
                    target.entity.clone(),
                    event_json.to_owned(),
                ));
                let platform =
                    self.0.platform.get().ok_or_else(|| anyhow::anyhow!("no platform"))?;
                let job = RunScript {
                    point: point.id.to_owned(),
                    entity: target.entity.clone(),
                    event_json: event_json.to_owned(),
                };
                platform.bus().enqueue(tx, &job, Enqueue::default()).await?;
                Ok(())
            })
        }

        fn delete_for_target<'a>(
            &'a self,
            _tx: &'a mut WriteTx,
            _scope: &'a ProjectScope,
            kind: &'a TargetKind,
            entity_id: &'a str,
        ) -> BoxFuture<'a, anyhow::Result<()>> {
            locked(&self.0.deleted).push((kind.id.to_owned(), entity_id.to_owned()));
            Box::pin(std::future::ready(Ok(())))
        }
    }

    impl JobHandler<RunScript> for Fake {
        async fn handle(&self, cx: JobCtx, job: RunScript) -> anyhow::Result<()> {
            let input = cx.platform.hook_input(&job.point, &job.event_json).await?;
            locked(&self.0.ran).push((job.point, input));
            Ok(())
        }
    }

    static THING: TargetKind = TargetKind { id: "hooktest.thing", noun: "thing", plural: "things" };

    #[derive(Debug)]
    struct Things;

    #[async_trait]
    impl TargetResolver for Things {
        async fn find(
            &self,
            _platform: &Platform,
            _scope: &WorkspaceScope,
            ids: &[String],
        ) -> anyhow::Result<Vec<TargetEntity>> {
            Ok(ids
                .iter()
                .filter(|id| id.starts_with("thing-"))
                .map(|id| TargetEntity { id: id.clone(), project_id: ProjectId::new() })
                .collect())
        }
    }

    fn sample() -> Value {
        json!({})
    }

    fn needs_ok(value: &Value) -> Result<(), String> {
        if value.get("ok").is_some() { Ok(()) } else { Err("missing ok".to_owned()) }
    }

    const fn sync(id: &'static str, on_failure: OnFailure) -> HookPoint {
        HookPoint {
            id,
            summary: "",
            sample,
            kind: HookKind::Sync { budget: Duration::from_millis(50), output: needs_ok },
            target: Some(&THING),
            caps: Caps { secrets: true, fetch: false },
            on_failure,
            redact_input: &[],
            docs: bizkit_core::hooks::HookDocs::NONE,
        }
    }

    const OPEN: HookPoint = sync("hooktest.open", OnFailure::Open);
    const CLOSED: HookPoint = sync("hooktest.closed", OnFailure::Closed);
    const AFTER: HookPoint = HookPoint {
        id: "hooktest.after",
        summary: "",
        sample,
        kind: HookKind::Async { event: Happened::NAME },
        target: Some(&THING),
        caps: Caps { secrets: true, fetch: true },
        on_failure: OnFailure::Open,
        redact_input: &[],
        docs: bizkit_core::hooks::HookDocs::NONE,
    };

    struct AfterSource;

    impl HookSource<Happened> for AfterSource {
        fn target(&self, event: &Happened) -> Option<HookTarget> {
            (!event.entity.is_empty())
                .then(|| HookTarget { scope: event.scope, entity: event.entity.clone() })
        }

        fn input(
            &self,
            _platform: &Platform,
            event: &Happened,
        ) -> impl Future<Output = anyhow::Result<Option<Value>>> + Send {
            std::future::ready(Ok(Some(json!({ "entity": event.entity }))))
        }
    }

    #[derive(Debug)]
    struct HookTest {
        runner: Option<Fake>,
    }

    impl Module for HookTest {
        fn name(&self) -> &'static str {
            "hooktest"
        }

        fn describe(&self) -> &'static str {
            "Hook tests"
        }

        fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
            cx.hook_target_kind(&THING, Things)?;
            cx.sync_hook(OPEN)?;
            cx.sync_hook(CLOSED)?;
            cx.async_hook::<Happened, _>(AFTER, AfterSource)?;
            if let Some(fake) = &self.runner {
                cx.job::<RunScript, _>(fake.clone())?;
                cx.hook_runner(fake.clone())?;
            }
            Ok(())
        }

        fn startup<'a>(&'a self, platform: &'a Platform) -> BoxFuture<'a, anyhow::Result<()>> {
            if let Some(fake) = &self.runner {
                fake.0.platform.get_or_init(|| platform.clone());
            }
            Box::pin(std::future::ready(Ok(())))
        }
    }

    async fn app() -> (TestApp, Fake) {
        let fake = Fake::default();
        let app = TestApp::builder().module(HookTest { runner: Some(fake.clone()) }).build().await;
        (app, fake)
    }

    fn scope() -> ProjectScope {
        ProjectScope::for_tests(WorkspaceId::new(), ProjectId::new())
    }

    fn target(entity: &str) -> HookTarget {
        HookTarget { scope: scope(), entity: entity.to_owned() }
    }

    fn failed(status: RunStatus, message: &str) -> SyncOutcome {
        SyncOutcome::Failed { status, message: message.to_owned() }
    }

    async fn call(app: &TestApp, point: &str) -> HookResult {
        app.platform().call_sync_hook(point, target("thing-1"), &json!({})).await
    }

    async fn job_count(app: &TestApp) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM jobs")
            .fetch_one(app.platform().db().read())
            .await
            .unwrap()
    }

    async fn publish<E: Event>(app: &TestApp, event: &E, commit: bool) {
        let platform = app.platform();
        let mut tx = platform.db().write().await.unwrap();
        platform.bus().publish(&mut tx, event).await.unwrap();
        if commit {
            tx.commit().await.unwrap();
        }
    }

    #[tokio::test]
    async fn no_script_continues_on_both_failure_modes() {
        let (app, fake) = app().await;
        assert_eq!(call(&app, "hooktest.open").await, HookResult::Continue);
        assert_eq!(call(&app, "hooktest.closed").await, HookResult::Continue);
        let calls = locked(&fake.0.sync_calls).clone();
        assert_eq!(
            calls,
            [
                ("hooktest.open".to_owned(), "thing-1".to_owned()),
                ("hooktest.closed".to_owned(), "thing-1".to_owned()),
            ],
            "the runner saw the point and the entity"
        );
    }

    #[tokio::test]
    async fn a_returned_value_passes_the_output_check() {
        let (app, fake) = app().await;
        *locked(&fake.0.outcome) = Some(SyncOutcome::Returned(json!({ "ok": true })));
        for point in ["hooktest.open", "hooktest.closed"] {
            assert_eq!(call(&app, point).await, HookResult::Returned(json!({ "ok": true })));
        }
    }

    #[tokio::test]
    async fn a_failed_run_follows_the_points_failure_mode() {
        let (app, fake) = app().await;
        *locked(&fake.0.outcome) = Some(failed(RunStatus::Error, "boom"));
        assert_eq!(call(&app, "hooktest.open").await, HookResult::Continue, "open continues");
        assert_eq!(
            call(&app, "hooktest.closed").await,
            HookResult::Rejected { status: RunStatus::Error, message: "boom".to_owned() },
            "closed rejects"
        );
        *locked(&fake.0.outcome) = Some(failed(RunStatus::Busy, "full"));
        assert_eq!(
            call(&app, "hooktest.closed").await,
            HookResult::Rejected { status: RunStatus::Busy, message: "full".to_owned() },
        );
    }

    #[tokio::test]
    async fn a_value_that_fails_the_output_check_is_invalid_output() {
        let (app, fake) = app().await;
        *locked(&fake.0.outcome) = Some(SyncOutcome::Returned(json!({ "nope": 1 })));
        assert_eq!(call(&app, "hooktest.open").await, HookResult::Continue);
        assert_eq!(
            call(&app, "hooktest.closed").await,
            HookResult::Rejected {
                status: RunStatus::InvalidOutput,
                message: "missing ok".to_owned()
            },
        );
    }

    #[tokio::test]
    async fn a_stuck_runner_times_out_after_the_budget_plus_one_second() {
        let (app, fake) = app().await;
        *locked(&fake.0.delay) = Duration::from_secs(30);
        let started = Instant::now();
        let open = call(&app, "hooktest.open").await;
        let closed = call(&app, "hooktest.closed").await;
        let elapsed = started.elapsed();
        assert_eq!(open, HookResult::Continue, "open continues");
        assert!(
            matches!(closed, HookResult::Rejected { status: RunStatus::Timeout, .. }),
            "{closed:?}"
        );
        assert!(
            elapsed >= Duration::from_millis(2_100) && elapsed < Duration::from_secs(6),
            "two calls waited 1.05 s each: {elapsed:?}"
        );
    }

    #[tokio::test]
    async fn unknown_and_async_points_continue() {
        let (app, fake) = app().await;
        *locked(&fake.0.outcome) = Some(failed(RunStatus::Error, "boom"));
        assert_eq!(call(&app, "hooktest.nope").await, HookResult::Continue);
        assert_eq!(call(&app, "hooktest.after").await, HookResult::Continue);
        assert!(locked(&fake.0.sync_calls).is_empty(), "the runner never ran");
    }

    #[tokio::test]
    async fn the_platform_lists_points_and_target_kinds() {
        let (app, _) = app().await;
        let platform = app.platform();
        let ids: Vec<&str> = platform.hook_points().iter().map(|point| point.id).collect();
        assert!(ids.contains(&"hooktest.open") && ids.contains(&"hooktest.after"), "{ids:?}");
        let closed = platform.hook_point("hooktest.closed").unwrap();
        assert!(closed.is_sync() && closed.on_failure == OnFailure::Closed);
    }

    #[tokio::test]
    async fn target_kinds_resolve_ids_for_scripts() {
        let (app, _) = app().await;
        let platform = app.platform();
        let (kind, resolver) = platform.hook_target_kind("hooktest.thing").unwrap();
        assert_eq!((kind.noun, kind.plural), ("thing", "things"));
        let scope = WorkspaceScope::for_tests(WorkspaceId::new());
        let found = resolver
            .find(platform, &scope, &["thing-1".to_owned(), "other".to_owned()])
            .await
            .unwrap();
        assert_eq!(found.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["thing-1"]);
        assert!(platform.hook_target_kind("hooktest.none").is_none());
    }

    fn happened(entity: &str) -> Happened {
        Happened { scope: scope(), entity: entity.to_owned() }
    }

    #[tokio::test]
    async fn publishing_queues_one_job_through_the_runner_in_the_transaction() {
        let (app, fake) = app().await;
        let event = happened("thing-7");
        publish(&app, &event, true).await;
        assert_eq!(job_count(&app).await, 1, "one job, no intermediate hop");
        let enqueued = locked(&fake.0.enqueued).clone();
        assert_eq!(enqueued.len(), 1);
        assert_eq!(enqueued[0].0, "hooktest.after");
        assert_eq!(enqueued[0].1, "thing-7", "target from the event");
        assert_eq!(serde_json::from_str::<Value>(&enqueued[0].2).unwrap()["entity"], "thing-7");

        let run = app.run_jobs().await;
        assert_eq!(run.done, 1, "{run:?}");
        let ran = locked(&fake.0.ran).clone();
        assert_eq!(ran, [("hooktest.after".to_owned(), Some(json!({ "entity": "thing-7" })))]);
    }

    #[tokio::test]
    async fn a_rolled_back_publish_writes_nothing() {
        let (app, fake) = app().await;
        publish(&app, &happened("thing-7"), false).await;
        assert_eq!(job_count(&app).await, 0, "the job rolled back with the transaction");
        assert_eq!(locked(&fake.0.enqueued).len(), 1, "the runner ran inside it");
    }

    #[tokio::test]
    async fn an_event_without_an_async_point_writes_nothing() {
        let (app, fake) = app().await;
        publish(&app, &Unrelated { n: 1 }, true).await;
        assert_eq!(job_count(&app).await, 0);
        assert!(locked(&fake.0.enqueued).is_empty(), "the runner wasn't asked");
    }

    #[tokio::test]
    async fn a_source_that_skips_the_event_writes_nothing() {
        let (app, fake) = app().await;
        publish(&app, &happened(""), true).await;
        assert_eq!(job_count(&app).await, 0);
        assert!(locked(&fake.0.enqueued).is_empty());
    }

    #[tokio::test]
    async fn hook_input_skips_unknown_points() {
        let (app, _) = app().await;
        let event = serde_json::to_string(&happened("thing-2")).unwrap();
        let platform = app.platform();
        assert_eq!(
            platform.hook_input("hooktest.after", &event).await.unwrap(),
            Some(json!({ "entity": "thing-2" }))
        );
        assert_eq!(platform.hook_input("hooktest.open", &event).await.unwrap(), None, "sync");
        assert_eq!(platform.hook_input("hooktest.nope", &event).await.unwrap(), None);
        assert!(platform.hook_input("hooktest.after", "{").await.is_err(), "bad event JSON");
    }

    #[tokio::test]
    async fn without_a_runner_every_point_is_inert() {
        let app = TestApp::builder().module(HookTest { runner: None }).build().await;
        assert_eq!(call(&app, "hooktest.closed").await, HookResult::Continue);
        publish(&app, &happened("thing-1"), true).await;
        assert_eq!(job_count(&app).await, 0, "NoHooks queues nothing");
    }

    #[tokio::test]
    async fn deleting_a_target_asks_the_runner_in_the_callers_transaction() {
        let (app, fake) = app().await;
        let platform = app.platform();
        let mut tx = platform.db().write().await.unwrap();
        platform.hook_target_deleted(&mut tx, &THING, &scope(), "thing-3").await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(
            locked(&fake.0.deleted).clone(),
            [("hooktest.thing".to_owned(), "thing-3".to_owned())]
        );
    }

    fn fire_path(workspace: WorkspaceId, project: ProjectId) -> String {
        format!("/__test/hooks/workspaces/{workspace}/projects/{project}/fire")
    }

    #[tokio::test]
    async fn the_test_point_runs_scripts_for_a_fired_event() {
        let (app, fake) = app().await;
        let owner = app.seed_user("a@example.com").await;
        let workspace =
            app.seed_workspace("acme", &[(owner.id, bizkit_core::ops::Role::Admin)]).await;
        let project = app.seed_project(workspace, "site").await;
        let point = app.platform().hook_point("test.event").unwrap();
        assert!(point.caps.secrets && point.caps.fetch);
        assert_eq!(point.target.map(|kind| kind.id), Some("test.thing"));

        let response = app
            .client()
            .send_unchecked(
                Method::POST,
                &fire_path(workspace, project),
                Some(&json!({ "hello": 1 })),
            )
            .await;
        response.expect(StatusCode::NO_CONTENT);
        assert_eq!(job_count(&app).await, 1);
        let enqueued = locked(&fake.0.enqueued).clone();
        assert_eq!(enqueued[0].0, "test.event");
        assert_eq!(enqueued[0].1, project.to_string(), "the project is the thing");

        app.run_jobs().await;
        let ran = locked(&fake.0.ran).clone();
        assert_eq!(ran, [("test.event".to_owned(), Some(json!({ "hello": 1 })))]);
        let fired: TestEventFired = serde_json::from_str(&enqueued[0].2).unwrap();
        assert_eq!(fired.payload, json!({ "hello": 1 }));
    }

    #[tokio::test]
    async fn firing_checks_the_project_belongs_to_the_workspace() {
        let (app, fake) = app().await;
        let owner = app.seed_user("a@example.com").await;
        let workspace =
            app.seed_workspace("acme", &[(owner.id, bizkit_core::ops::Role::Admin)]).await;
        let other = app.seed_workspace("other", &[(owner.id, bizkit_core::ops::Role::Admin)]).await;
        let project = app.seed_project(other, "site").await;
        let response = app
            .client()
            .send_unchecked(Method::POST, &fire_path(workspace, project), Some(&json!({})))
            .await;
        response.expect(StatusCode::NOT_FOUND);
        assert_eq!(job_count(&app).await, 0);
        assert!(locked(&fake.0.enqueued).is_empty());
    }
}
