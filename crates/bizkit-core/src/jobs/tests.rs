//! Worker behavior that needs private hooks: the shutdown grace period and
//! the done-row sweep. Retries, lanes and events are in the testkit tests.

use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

use super::{Bus, Enqueue, Event, EventFanOut, Handlers, Job, JobCtx, JobHandler};
use crate::db::WriteTx;
use crate::time::{FakeClock, UnixMillis};
use crate::{App, AppOptions, Config, Module, ModuleContext, Platform};

#[derive(Debug, Serialize, Deserialize)]
struct Hang;

impl Job for Hang {
    const KIND: &'static str = "jobunit.hang";
}

#[derive(Debug, Clone, Default)]
struct HangHandler {
    started: Arc<Notify>,
}

impl JobHandler<Hang> for HangHandler {
    async fn handle(&self, _cx: JobCtx, _job: Hang) -> anyhow::Result<()> {
        self.started.notify_one();
        std::future::pending().await
    }
}

#[derive(Debug, Clone, Default)]
struct JobUnit {
    handler: HangHandler,
}

impl Module for JobUnit {
    fn name(&self) -> &'static str {
        "jobunit"
    }

    fn describe(&self) -> &'static str {
        "Test jobs"
    }

    fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
        cx.job(self.handler.clone())
    }
}

async fn app(module: JobUnit) -> (Platform, Arc<FakeClock>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(FakeClock::new(UnixMillis(1_700_000_000_000)));
    let options =
        AppOptions { clock: Arc::<FakeClock>::clone(&clock), ..crate::testing::options() };
    let config = Config { data_dir: dir.path().to_path_buf(), ..Config::default() };
    let app = App::build(config, vec![Box::new(module)], options).await.unwrap();
    (app.platform, clock, dir)
}

async fn statuses(platform: &Platform) -> Vec<(String, i64)> {
    sqlx::query_as("SELECT status, attempts FROM jobs ORDER BY id")
        .fetch_all(platform.db().read())
        .await
        .unwrap()
}

#[tokio::test]
async fn a_job_still_running_after_the_shutdown_grace_goes_back_to_the_queue() {
    let module = JobUnit::default();
    let started = Arc::clone(&module.handler.started);
    let (platform, _clock, _dir) = app(module).await;
    let mut tx = platform.db().write().await.unwrap();
    platform.bus().enqueue(&mut tx, &Hang, Enqueue::default()).await.unwrap();
    tx.commit().await.unwrap();

    let worker = platform.worker().with_grace(Duration::from_millis(20));
    let running = tokio::spawn({
        let stop = platform.shutdown_token();
        async move { worker.run(stop).await }
    });
    tokio::time::timeout(Duration::from_secs(5), started.notified()).await.unwrap();
    platform.begin_shutdown();
    tokio::time::timeout(Duration::from_secs(5), running).await.unwrap().unwrap();

    assert_eq!(
        statuses(&platform).await,
        [("queued".to_owned(), 0)],
        "released, and the interrupted attempt does not count"
    );
}

#[tokio::test]
async fn sweep_deletes_done_rows_after_seven_days_only() {
    let (platform, clock, _dir) = app(JobUnit::default()).await;
    let now = platform.now();
    let mut tx = platform.db().write().await.unwrap();
    for (status, age_days) in [("done", 8), ("done", 6), ("dead", 8), ("queued", 8)] {
        let at = now.minus(Duration::from_hours(24 * age_days));
        sqlx::query(
            "INSERT INTO jobs (kind, payload, status, attempts, max_attempts, run_at, created_at, updated_at)
             VALUES ('jobunit.hang', '{}', ?, 0, 5, ?, ?, ?)",
        )
        .bind(status)
        .bind(UnixMillis(i64::MAX))
        .bind(at)
        .bind(at)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();

    assert_eq!(platform.worker().sweep().await.unwrap(), 1, "one old done row");
    let left: Vec<String> =
        statuses(&platform).await.into_iter().map(|(status, _)| status).collect();
    assert_eq!(left, ["done", "dead", "queued"], "recent done, dead and queued rows stay");

    clock.advance(Duration::from_hours(24 * 2));
    assert_eq!(platform.worker().sweep().await.unwrap(), 1, "the 6 day old row ages out");
}

#[derive(Debug, Serialize, Deserialize)]
struct Ping {
    n: u32,
}

impl Event for Ping {
    const NAME: &'static str = "jobunit.ping";
}

/// Records what `publish` hands it, and fails on request.
#[derive(Debug, Default)]
struct Spy {
    calls: std::sync::Mutex<Vec<(String, String)>>,
    fail: bool,
}

impl EventFanOut for Arc<Spy> {
    fn fan_out<'a>(
        &'a self,
        _tx: &'a mut WriteTx,
        event: &'a str,
        payload: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<()>> {
        if let Ok(mut calls) = self.calls.lock() {
            calls.push((event.to_owned(), payload.to_owned()));
        }
        let result = if self.fail { Err(anyhow::anyhow!("spy fails")) } else { Ok(()) };
        Box::pin(std::future::ready(result))
    }
}

async fn publish_with(spy: &Arc<Spy>) -> anyhow::Result<()> {
    let (platform, clock, _dir) = app(JobUnit::default()).await;
    let mut handlers = Handlers::default();
    handlers.fan_outs.push(Arc::new(Arc::clone(spy)));
    let bus = Bus::new(Arc::new(handlers), clock);
    let mut tx = platform.db().write().await?;
    bus.publish(&mut tx, &Ping { n: 3 }).await
}

#[tokio::test]
async fn publish_calls_each_fan_out_even_without_subscribers() {
    let spy = Arc::new(Spy::default());
    publish_with(&spy).await.unwrap();
    let calls = spy.calls.lock().unwrap().clone();
    assert_eq!(calls, [("jobunit.ping".to_owned(), r#"{"n":3}"#.to_owned())], "name and payload");
}

#[tokio::test]
async fn a_failing_fan_out_fails_the_publish() {
    let spy = Arc::new(Spy { fail: true, ..Spy::default() });
    let err = publish_with(&spy).await.unwrap_err();
    assert!(format!("{err:#}").contains("spy fails"), "{err:#}");
}
