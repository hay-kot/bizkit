//! Worker behavior that needs private hooks: the shutdown grace period and
//! the done-row sweep. Retries, lanes and events are in the testkit tests.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

use super::{
    Bus, Enqueue, Event, EventFanOut, Handlers, Job, JobCtx, JobHandler, PeriodicCtx,
    PeriodicHandler,
};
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

/// Counts its runs and fails when asked.
#[derive(Debug, Clone, Default)]
struct Counter {
    runs: Arc<AtomicU32>,
    fail: bool,
}

impl PeriodicHandler for Counter {
    fn run(&self, _cx: PeriodicCtx) -> impl Future<Output = anyhow::Result<()>> + Send {
        self.runs.fetch_add(1, Ordering::SeqCst);
        std::future::ready(if self.fail { Err(anyhow::anyhow!("counter fails")) } else { Ok(()) })
    }
}

#[derive(Debug, Clone, Default)]
struct JobUnit {
    handler: HangHandler,
    tick: Counter,
    boom: Counter,
}

impl Module for JobUnit {
    fn name(&self) -> &'static str {
        "jobunit"
    }

    fn describe(&self) -> &'static str {
        "Test jobs"
    }

    fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
        cx.job(self.handler.clone())?;
        cx.periodic("jobunit.tick", Duration::from_mins(10), self.tick.clone())?;
        cx.periodic("jobunit.boom", Duration::from_hours(1), self.boom.clone())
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

const TICK_EVERY: Duration = Duration::from_mins(10);

async fn next_at(platform: &Platform, name: &str) -> (i64, Option<i64>) {
    sqlx::query_as("SELECT next_at, locked_until FROM periodic_runs WHERE name = ?")
        .bind(name)
        .fetch_one(platform.db().read())
        .await
        .unwrap()
}

#[derive(Debug, Clone, Copy, Default)]
struct Noop;

impl PeriodicHandler for Noop {
    fn run(&self, _cx: PeriodicCtx) -> impl Future<Output = anyhow::Result<()>> + Send {
        std::future::ready(Ok(()))
    }
}

#[derive(Debug)]
struct Registers(fn(&mut ModuleContext<'_>) -> anyhow::Result<()>);

impl Module for Registers {
    fn name(&self) -> &'static str {
        "jobunit"
    }

    fn describe(&self) -> &'static str {
        "Registration probe"
    }

    fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
        (self.0)(cx)
    }
}

async fn registration_error(register: fn(&mut ModuleContext<'_>) -> anyhow::Result<()>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let config = Config { data_dir: dir.path().to_path_buf(), ..Config::default() };
    let modules: Vec<Box<dyn Module>> = vec![Box::new(Registers(register))];
    let err = App::build(config, modules, crate::testing::options()).await.unwrap_err();
    format!("{err:#}")
}

#[tokio::test]
async fn registration_rejects_duplicates_bad_names_foreign_names_and_a_zero_interval() {
    let twice = registration_error(|cx| {
        cx.periodic("jobunit.a", TICK_EVERY, Noop)?;
        cx.periodic("jobunit.a", TICK_EVERY, Noop)
    })
    .await;
    assert!(twice.contains("already registered"), "{twice}");

    let shouting = registration_error(|cx| cx.periodic("jobunit.Bad Name", TICK_EVERY, Noop)).await;
    assert!(shouting.contains("lowercase letters"), "{shouting}");

    let foreign = registration_error(|cx| cx.periodic("forms.cleanup", TICK_EVERY, Noop)).await;
    assert!(foreign.contains("must start with the module name"), "{foreign}");

    let never = registration_error(|cx| cx.periodic("jobunit.a", Duration::ZERO, Noop)).await;
    assert!(never.contains("zero interval"), "{never}");
}

#[tokio::test]
async fn a_handler_runs_once_when_due_and_waits_a_full_interval_after() {
    let module = JobUnit::default();
    let ticks = Arc::clone(&module.tick.runs);
    let (platform, clock, _dir) = app(module).await;
    let worker = platform.worker();

    let stats = worker.run_due().await.unwrap();
    assert_eq!(ticks.load(Ordering::SeqCst), 1, "due at startup");
    assert_eq!(stats.periodic, 3, "core.auth_sweep, tick and boom ran");
    let (next, locked) = next_at(&platform, "jobunit.tick").await;
    assert_eq!(
        (next, locked),
        (platform.now().plus(TICK_EVERY).0, None),
        "next_at moved, unlocked"
    );

    clock.advance(Duration::from_secs(10 * 60 - 1));
    assert_eq!(worker.run_due().await.unwrap().periodic, 0, "not due yet");
    assert_eq!(ticks.load(Ordering::SeqCst), 1, "a handler that is not due does not run");

    clock.advance(Duration::from_secs(1));
    worker.run_due().await.unwrap();
    assert_eq!(ticks.load(Ordering::SeqCst), 2, "due again");
}

#[tokio::test]
async fn a_failing_handler_waits_a_full_interval_and_does_not_retry() {
    let module =
        JobUnit { boom: Counter { fail: true, ..Counter::default() }, ..JobUnit::default() };
    let booms = Arc::clone(&module.boom.runs);
    let (platform, clock, _dir) = app(module).await;
    let worker = platform.worker();

    worker.run_due().await.unwrap();
    assert_eq!(booms.load(Ordering::SeqCst), 1);
    let (next, locked) = next_at(&platform, "jobunit.boom").await;
    assert_eq!(
        (next, locked),
        (platform.now().plus(Duration::from_hours(1)).0, None),
        "failure schedules the next run and clears the lock"
    );
    clock.advance(Duration::from_mins(30));
    worker.run_due().await.unwrap();
    assert_eq!(booms.load(Ordering::SeqCst), 1, "no retry before the interval ends");
}

#[tokio::test]
async fn only_one_claim_of_a_due_handler_wins_until_the_lock_expires() {
    let (platform, clock, _dir) = app(JobUnit::default()).await;
    let claim = || async {
        let mut tx = platform.db().write().await.unwrap();
        let won = super::periodic::claim(&mut tx, "jobunit.tick", platform.now()).await.unwrap();
        tx.commit().await.unwrap();
        won
    };
    assert!(claim().await, "first claim");
    assert!(!claim().await, "second claim while locked");
    clock.advance(super::store::LOCK + Duration::from_secs(1));
    assert!(claim().await, "a crashed holder's lock expires");
}

#[tokio::test]
async fn registering_again_keeps_the_stored_next_at() {
    let (platform, _clock, _dir) = app(JobUnit::default()).await;
    let later = platform.now().plus(Duration::from_hours(5));
    let mut tx = platform.db().write().await.unwrap();
    sqlx::query("UPDATE periodic_runs SET next_at = ? WHERE name = 'jobunit.tick'")
        .bind(later)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    platform.worker().register_periodic().await.unwrap();
    assert_eq!(next_at(&platform, "jobunit.tick").await.0, later.0, "kept");
}

#[tokio::test]
async fn registering_deletes_rows_of_handlers_that_are_gone() {
    let (platform, _clock, _dir) = app(JobUnit::default()).await;
    let mut tx = platform.db().write().await.unwrap();
    sqlx::query("INSERT INTO periodic_runs (name, next_at) VALUES ('jobunit.removed', 0)")
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    platform.worker().register_periodic().await.unwrap();

    let names: Vec<String> = sqlx::query_scalar("SELECT name FROM periodic_runs ORDER BY name")
        .fetch_all(platform.db().read())
        .await
        .unwrap();
    assert!(!names.iter().any(|name| name == "jobunit.removed"), "gone: {names:?}");
    assert!(names.iter().any(|name| name == "jobunit.tick"), "kept: {names:?}");
}
