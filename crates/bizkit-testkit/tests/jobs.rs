//! The worker: retry, backoff, dead-letter, panics, lanes and timeouts.

#[cfg(test)]
mod jobs {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    use bizkit_core::jobs::{Enqueue, Job, JobCtx, JobHandler, Lane};
    use bizkit_core::{Module, ModuleContext};
    use bizkit_testkit::TestApp;
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Serialize, Deserialize)]
    struct Flaky {
        fail_times: u32,
        panic: bool,
    }

    impl Job for Flaky {
        const KIND: &'static str = "jobtest.flaky";
        const MAX_ATTEMPTS: u32 = 3;
    }

    #[derive(Debug, Clone, Default)]
    struct FlakyHandler {
        calls: Arc<AtomicU32>,
    }

    impl JobHandler<Flaky> for FlakyHandler {
        fn handle(
            &self,
            _cx: JobCtx,
            job: Flaky,
        ) -> impl Future<Output = anyhow::Result<()>> + Send {
            let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
            assert!(!job.panic, "handler told to panic");
            let result = if call <= job.fail_times {
                Err(anyhow::anyhow!("failure {call}"))
            } else {
                Ok(())
            };
            std::future::ready(result)
        }
    }

    #[derive(Debug, Clone, Default)]
    struct JobTest {
        handler: FlakyHandler,
    }

    impl Module for JobTest {
        fn name(&self) -> &'static str {
            "jobtest"
        }

        fn describe(&self) -> &'static str {
            "Flaky jobs"
        }

        fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
            cx.job(self.handler.clone())
        }
    }

    async fn enqueue<J: Job>(app: &TestApp, job: &J) {
        let platform = app.platform();
        let mut tx = platform.db().write().await.unwrap();
        platform.bus().enqueue(&mut tx, job, Enqueue::default()).await.unwrap();
        tx.commit().await.unwrap();
    }

    async fn app_with_job(job: Flaky) -> (TestApp, Arc<AtomicU32>) {
        let module = JobTest::default();
        let calls = Arc::clone(&module.handler.calls);
        let app = TestApp::builder().module(module).build().await;
        enqueue(&app, &job).await;
        (app, calls)
    }

    async fn job_row(app: &TestApp, kind: &str) -> (String, i64, Option<String>) {
        sqlx::query_as("SELECT status, attempts, last_error FROM jobs WHERE kind = ?")
            .bind(kind)
            .fetch_one(app.platform().db().read())
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn failures_retry_with_backoff() {
        let (app, calls) = app_with_job(Flaky { fail_times: 1, panic: false }).await;
        let first = app.run_jobs().await;
        assert_eq!((first.done, first.retried, first.dead), (0, 1, 0), "first attempt fails");
        assert_eq!(app.run_jobs().await.retried, 0, "not due again yet");

        app.clock.advance(Duration::from_secs(2));
        let second = app.run_jobs().await;
        assert_eq!(second.done, 1, "second attempt succeeds after 2 s");
        assert_eq!(calls.load(Ordering::SeqCst), 2, "two calls");
        assert_eq!(job_row(&app, "jobtest.flaky").await.0, "done", "done");
    }

    #[tokio::test]
    async fn jobs_go_dead_after_max_attempts() {
        let (app, _) = app_with_job(Flaky { fail_times: 10, panic: false }).await;
        for _ in 0..3 {
            app.run_jobs().await;
            app.clock.advance(Duration::from_mins(1));
        }
        let (status, attempts, last_error) = job_row(&app, "jobtest.flaky").await;
        assert_eq!((status.as_str(), attempts), ("dead", 3), "dead after three attempts");
        assert_eq!(last_error.as_deref(), Some("failure 3"), "keeps the last error");
    }

    #[tokio::test]
    async fn a_panicking_handler_counts_as_a_failure() {
        let (app, _) = app_with_job(Flaky { fail_times: 0, panic: true }).await;
        let run = app.run_jobs().await;
        assert_eq!(run.retried, 1, "the panic was caught and retried");
        let (status, _, last_error) = job_row(&app, "jobtest.flaky").await;
        assert_eq!(status, "queued", "requeued");
        assert!(last_error.is_some_and(|e| e.contains("handler panicked")), "panic recorded");
    }

    #[tokio::test]
    async fn a_job_queued_for_later_waits_for_its_time() {
        let app = TestApp::builder().module(JobTest::default()).build().await;
        let later = app.platform().now().plus(Duration::from_mins(10));
        let platform = app.platform();
        let mut tx = platform.db().write().await.unwrap();
        let job = Flaky { fail_times: 0, panic: false };
        platform.bus().enqueue(&mut tx, &job, Enqueue { run_at: Some(later) }).await.unwrap();
        tx.commit().await.unwrap();

        assert_eq!(app.run_jobs().await.done, 0, "not due yet");
        app.clock.advance(Duration::from_mins(10));
        assert_eq!(app.run_jobs().await.done, 1, "due at run_at");
    }

    #[tokio::test]
    async fn enqueueing_an_unregistered_kind_fails() {
        let app = TestApp::new().await;
        let platform = app.platform();
        let mut tx = platform.db().write().await.unwrap();
        let job = Flaky { fail_times: 0, panic: false };
        let enqueued = platform.bus().enqueue(&mut tx, &job, Enqueue::default()).await;
        assert!(enqueued.is_err(), "no handler registered");
    }

    #[tokio::test]
    async fn a_rolled_back_enqueue_writes_nothing() {
        let app = TestApp::builder().module(JobTest::default()).build().await;
        let platform = app.platform();
        let mut tx = platform.db().write().await.unwrap();
        let job = Flaky { fail_times: 0, panic: false };
        platform.bus().enqueue(&mut tx, &job, Enqueue::default()).await.unwrap();
        drop(tx);
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs")
            .fetch_one(platform.db().read())
            .await
            .unwrap();
        assert_eq!(rows, 0, "the transaction never committed");
    }

    #[tokio::test]
    async fn the_request_id_travels_with_the_job() {
        let app = TestApp::builder().module(JobTest::default()).build().await;
        let platform = app.platform();
        let mut tx = platform.db().write().await.unwrap().with_request_id("req-9");
        let job = Flaky { fail_times: 0, panic: false };
        platform.bus().enqueue(&mut tx, &job, Enqueue::default()).await.unwrap();
        tx.commit().await.unwrap();
        let id: Option<String> = sqlx::query_scalar("SELECT request_id FROM jobs")
            .fetch_one(platform.db().read())
            .await
            .unwrap();
        assert_eq!(id.as_deref(), Some("req-9"), "stored with the row");
    }

    /// Waits in its own lane until the test releases it.
    #[derive(Debug, Serialize, Deserialize)]
    struct Blocker;

    impl Job for Blocker {
        const KIND: &'static str = "lanetest.block";
        const LANE: Lane = Lane { name: "lanetest", concurrency: 1 };
    }

    #[derive(Debug, Clone, Default)]
    struct BlockerHandler {
        started: Arc<tokio::sync::Notify>,
        release: Arc<tokio::sync::Notify>,
    }

    impl JobHandler<Blocker> for BlockerHandler {
        fn handle(
            &self,
            _cx: JobCtx,
            _job: Blocker,
        ) -> impl Future<Output = anyhow::Result<()>> + Send {
            let handler = self.clone();
            async move {
                handler.started.notify_one();
                handler.release.notified().await;
                Ok(())
            }
        }
    }

    /// Sleeps longer than its timeout.
    #[derive(Debug, Serialize, Deserialize)]
    struct Sleeper;

    impl Job for Sleeper {
        const KIND: &'static str = "lanetest.sleep";
        const TIMEOUT: Duration = Duration::from_millis(50);
    }

    #[derive(Debug, Clone, Copy)]
    struct SleeperHandler;

    impl JobHandler<Sleeper> for SleeperHandler {
        async fn handle(&self, _cx: JobCtx, _job: Sleeper) -> anyhow::Result<()> {
            tokio::time::sleep(Duration::from_secs(5)).await;
            Ok(())
        }
    }

    /// Runs in the default lane, to show a blocked lane doesn't hold it up.
    #[derive(Debug, Serialize, Deserialize)]
    struct Quick;

    impl Job for Quick {
        const KIND: &'static str = "lanetest.quick";
    }

    #[derive(Debug, Clone, Default)]
    struct QuickHandler {
        ran: Arc<tokio::sync::Notify>,
    }

    impl JobHandler<Quick> for QuickHandler {
        fn handle(
            &self,
            _cx: JobCtx,
            _job: Quick,
        ) -> impl Future<Output = anyhow::Result<()>> + Send {
            self.ran.notify_one();
            std::future::ready(Ok(()))
        }
    }

    #[derive(Debug, Clone, Default)]
    struct LaneTest {
        blocker: BlockerHandler,
        quick: QuickHandler,
    }

    impl Module for LaneTest {
        fn name(&self) -> &'static str {
            "lanetest"
        }

        fn describe(&self) -> &'static str {
            "Lane tests"
        }

        fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
            cx.job(self.blocker.clone())?;
            cx.job(SleeperHandler)?;
            cx.job(self.quick.clone())
        }
    }

    #[tokio::test]
    async fn a_blocked_lane_does_not_hold_up_the_default_lane() {
        let module = LaneTest::default();
        let (blocker, quick) = (module.blocker.clone(), module.quick.clone());
        let app = TestApp::builder().module(module).build().await;
        let platform = app.platform();
        let worker = platform.worker();
        let stop = platform.shutdown_token();
        let running = tokio::spawn(async move { worker.run(stop).await });

        enqueue(&app, &Blocker).await;
        tokio::time::timeout(Duration::from_secs(5), blocker.started.notified())
            .await
            .expect("the lane job starts");
        enqueue(&app, &Quick).await;
        tokio::time::timeout(Duration::from_secs(5), quick.ran.notified())
            .await
            .expect("the default lane job ran while the other lane was blocked");

        blocker.release.notify_one();
        platform.begin_shutdown();
        running.await.unwrap();
    }

    #[tokio::test]
    async fn a_job_past_its_timeout_fails_and_retries() {
        let app = TestApp::builder().module(LaneTest::default()).build().await;
        enqueue(&app, &Sleeper).await;
        let run = app.run_jobs().await;
        assert_eq!(run.retried, 1, "the timed-out attempt is retried");
        let (status, _, last_error) = job_row(&app, "lanetest.sleep").await;
        assert_eq!(status, "queued", "requeued");
        assert!(last_error.is_some_and(|e| e.contains("timed out")), "timeout recorded");
    }

    #[tokio::test]
    async fn running_due_jobs_covers_every_lane() {
        let module = LaneTest::default();
        let blocker = module.blocker.clone();
        let app = TestApp::builder().module(module).build().await;
        blocker.release.notify_one();
        enqueue(&app, &Blocker).await;
        let mut tx = app.platform().db().write().await.unwrap();
        sqlx::query(
            "INSERT INTO jobs (kind, payload, status, attempts, max_attempts, run_at, created_at, updated_at)
             VALUES ('gone.kind', '{}', 'queued', 0, 5, 0, 0, 0)",
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        let run = app.run_jobs().await;
        assert_eq!(run.done, 1, "the lane job ran");
        assert_eq!(run.dead, 1, "the unknown kind went dead in the default lane");
    }

    #[derive(Debug, Serialize, Deserialize)]
    struct TooSlow;

    impl Job for TooSlow {
        const KIND: &'static str = "slowtest.job";
        const TIMEOUT: Duration = Duration::from_mins(6);
    }

    #[derive(Debug, Clone, Copy)]
    struct TooSlowHandler;

    impl JobHandler<TooSlow> for TooSlowHandler {
        fn handle(
            &self,
            _cx: JobCtx,
            _job: TooSlow,
        ) -> impl Future<Output = anyhow::Result<()>> + Send {
            std::future::ready(Ok(()))
        }
    }

    #[derive(Debug)]
    struct SlowTest;

    impl Module for SlowTest {
        fn name(&self) -> &'static str {
            "slowtest"
        }

        fn describe(&self) -> &'static str {
            "Slow jobs"
        }

        fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
            cx.job(TooSlowHandler)
        }
    }

    #[tokio::test]
    #[should_panic(expected = "at most")]
    async fn a_timeout_past_the_claim_lock_fails_registration() {
        TestApp::builder().module(SlowTest).build().await;
    }

    /// A kind that belongs to another module.
    #[derive(Debug, Serialize, Deserialize)]
    struct Foreign;

    impl Job for Foreign {
        const KIND: &'static str = "someoneelse.job";
    }

    /// A lane that belongs to another module.
    #[derive(Debug, Serialize, Deserialize)]
    struct WrongLane;

    impl Job for WrongLane {
        const KIND: &'static str = "ownership.job";
        const LANE: Lane = Lane { name: "someoneelse", concurrency: 1 };
    }

    #[derive(Debug, Clone, Copy)]
    struct Noop;

    impl JobHandler<Foreign> for Noop {
        fn handle(
            &self,
            _cx: JobCtx,
            _job: Foreign,
        ) -> impl Future<Output = anyhow::Result<()>> + Send {
            std::future::ready(Ok(()))
        }
    }

    impl JobHandler<WrongLane> for Noop {
        fn handle(
            &self,
            _cx: JobCtx,
            _job: WrongLane,
        ) -> impl Future<Output = anyhow::Result<()>> + Send {
            std::future::ready(Ok(()))
        }
    }

    #[derive(Debug)]
    struct Ownership;

    impl Module for Ownership {
        fn name(&self) -> &'static str {
            "ownership"
        }

        fn describe(&self) -> &'static str {
            "Registration rules"
        }

        fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
            let foreign = cx.job::<Foreign, _>(Noop).unwrap_err().to_string();
            assert!(foreign.contains("must start with the module name"), "{foreign}");
            let lane = cx.job::<WrongLane, _>(Noop).unwrap_err().to_string();
            assert!(lane.contains("lane names must start with the module name"), "{lane}");
            Ok(())
        }
    }

    #[tokio::test]
    async fn modules_register_only_their_own_kinds_and_lanes() {
        TestApp::builder().module(Ownership).build().await;
    }

    #[derive(Debug)]
    struct Twice;

    impl Module for Twice {
        fn name(&self) -> &'static str {
            "jobtest"
        }

        fn describe(&self) -> &'static str {
            "Registers a kind twice"
        }

        fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
            cx.job(FlakyHandler::default())?;
            cx.job(FlakyHandler::default())
        }
    }

    #[tokio::test]
    #[should_panic(expected = "already registered")]
    async fn a_kind_registered_twice_fails_registration() {
        TestApp::builder().module(Twice).build().await;
    }
}
