use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bizkit_core::egress::{HttpClient, RecordingHttp};
use serde_json::json;

use super::*;

const MIB: usize = 1 << 20;
/// A native sort that ignores the interrupt for well over a sync budget.
const LONG_SORT: &str = "export default () => { const a = JSON.parse('[' + '7,3,9,1,'.repeat(2.5e5) + '1]'); a.sort(); return 1 }";

fn http() -> Arc<dyn HttpClient> {
    Arc::new(RecordingHttp::new())
}

fn small(queue: usize) -> SandboxConfig {
    let limits = PoolLimits { memory: 128 * MIB, stack: 256 << 10, queue };
    SandboxConfig { threads: 1, sync: limits, async_: limits }
}

fn request(source: &str) -> RunRequest {
    RunRequest {
        source: Arc::from(source),
        input: json!({ "name": "Ada" }),
        secrets: None,
        unreadable_secrets: Vec::new(),
        fetch: false,
        capabilities: None,
    }
}

#[test]
fn production_limits_follow_the_design() {
    let config = SandboxConfig::default();
    assert_eq!(config.threads, 2, "threads per pool");
    assert_eq!((config.sync.queue, config.async_.queue), (8, 8), "queues");
    assert_eq!((config.sync.memory, config.async_.memory), (8 * MIB, 32 * MIB), "heaps");
    assert_eq!((config.sync.stack, config.async_.stack), (256 << 10, 256 << 10), "JS stacks");
}

#[tokio::test]
async fn pools_start_threads_on_their_first_run() {
    let sandbox = Sandbox::new(http());
    assert!(!sandbox.sync.is_started() && !sandbox.async_.is_started(), "nothing at start");
    let report = sandbox.run_sync(request("export default (i) => i.name"), MAX_SYNC_BUDGET).await;
    assert_eq!(report.output, Some(json!("Ada")), "{report:?}");
    assert!(sandbox.sync.is_started(), "the sync pool started");
    assert!(!sandbox.async_.is_started(), "the async pool did not");
    let later = sandbox.run_async(request("export default async () => 2")).await;
    assert_eq!(later.output, Some(json!(2)), "{later:?}");
    assert!(sandbox.async_.is_started(), "the async pool started");
}

#[tokio::test]
async fn a_busy_async_pool_does_not_slow_sync_runs() {
    let sandbox = Sandbox::with_config(http(), small(1));
    let busy = tokio::spawn({
        let sandbox = sandbox.clone();
        async move { sandbox.run_async(request(LONG_SORT)).await }
    });
    tokio::time::sleep(Duration::from_millis(30)).await;
    let start = Instant::now();
    let report = sandbox.run_sync(request("export default () => 1"), MAX_SYNC_BUDGET).await;
    assert_eq!(report.output, Some(json!(1)), "{report:?}");
    assert!(start.elapsed() < Duration::from_millis(200), "no wait for the async pool");
    busy.abort();
}

#[tokio::test]
async fn a_full_sync_queue_is_busy() {
    let sandbox = Sandbox::with_config(http(), small(1));
    let busy = tokio::spawn({
        let sandbox = sandbox.clone();
        async move { sandbox.run_sync(request(LONG_SORT), MAX_SYNC_BUDGET).await }
    });
    tokio::time::sleep(Duration::from_millis(30)).await;
    let queued = tokio::spawn({
        let sandbox = sandbox.clone();
        async move { sandbox.run_sync(request("export default () => 1"), MAX_SYNC_BUDGET).await }
    });
    tokio::time::sleep(Duration::from_millis(20)).await;
    let report = sandbox.run_sync(request("export default () => 1"), MAX_SYNC_BUDGET).await;
    assert_eq!(report.status, RunStatus::Busy, "{report:?}");
    assert_eq!(report.status.as_str(), "busy", "stored name");
    busy.abort();
    queued.abort();
}

#[tokio::test]
async fn sync_runs_answer_within_the_budget_plus_the_grace() {
    let sandbox = Sandbox::with_config(http(), small(4));
    let start = Instant::now();
    let report = sandbox
        .run_sync(request("export default () => { for (;;) {} }"), Duration::from_secs(5))
        .await;
    assert_eq!(report.status, RunStatus::Timeout, "the budget is cut to 100 ms: {report:?}");
    assert!(start.elapsed() < Duration::from_millis(400), "answered at once: {report:?}");
}

#[tokio::test]
async fn source_and_input_sizes_are_capped_per_pool() {
    let sandbox = Sandbox::new(http());
    let big_source = format!("export default () => 1; // {}", "x".repeat(MAX_SOURCE_BYTES));
    let report = sandbox.run_sync(request(&big_source), MAX_SYNC_BUDGET).await;
    assert_eq!(report.status, RunStatus::Error, "{report:?}");
    assert_eq!(sandbox.check(Arc::from(big_source)).await, Err("the script is over 64 KiB".into()));

    let mut big_input = request("export default () => 1");
    big_input.input = json!("x".repeat(100 << 10));
    let sync = sandbox.run_sync(big_input.clone(), MAX_SYNC_BUDGET).await;
    assert!(sync.error.unwrap().contains("over 64 KiB"), "sync cap");
    let asynchronous = sandbox.run_async(big_input.clone()).await;
    assert_eq!(asynchronous.status, RunStatus::Ok, "async takes 100 KiB: {asynchronous:?}");
    big_input.input = json!("x".repeat(300 << 10));
    let over = sandbox.run_async(big_input).await;
    assert!(over.error.unwrap().contains("over 256 KiB"), "async cap");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn secrets_are_redacted_from_errors_logs_and_output() {
    let sandbox = Sandbox::new(http());
    let mut req = request(
        "export default (input, ctx) => { ctx.log('key', ctx.secrets.KEY); if (input.name === 'Ada') return { echoed: ctx.secrets.KEY, short: ctx.secrets.PIN }; }",
    );
    req.secrets = Some(
        [("KEY".to_owned(), "s3cret&v".to_owned()), ("PIN".to_owned(), "12".to_owned())].into(),
    );
    let report = sandbox.run_async(req.clone()).await;
    assert_eq!(report.logs, ["key [secret:KEY]"], "logs");
    assert_eq!(report.output, Some(json!({ "echoed": "[secret:KEY]", "short": "12" })), "output");

    req.source =
        Arc::from("export default (i, ctx) => { throw new Error('bad ' + ctx.secrets.KEY) }");
    let failed = sandbox.run_async(req).await;
    assert_eq!(failed.status, RunStatus::Error, "{failed:?}");
    assert!(failed.error.as_deref().unwrap().contains("bad [secret:KEY]"), "{failed:?}");
}

#[tokio::test]
async fn unreadable_secrets_throw_only_when_read() {
    let sandbox = Sandbox::new(http());
    let mut req = request(
        "export default (i, ctx) => { const names = Object.keys(ctx.secrets); try { ctx.secrets.OLD } catch (e) { return [names, 'threw'] } }",
    );
    req.secrets = Some(BTreeMap::default());
    req.unreadable_secrets = vec!["OLD".to_owned()];
    let report = sandbox.run_async(req).await;
    assert_eq!(report.output, Some(json!([["OLD"], "threw"])), "{report:?}");
}
