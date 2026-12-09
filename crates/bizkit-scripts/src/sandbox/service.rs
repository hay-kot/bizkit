//! The sandbox the scripts module calls: a sync pool for hook points that
//! block a request, and an async pool for background jobs.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use bizkit_core::egress::HttpClient;

use super::capability::CapabilityEndpoint;
use super::fetch::FetchEndpoint;
use super::{CapabilityGrant, Job, PoolLimits, RunReport, RunStatus, SandboxPool};

/// The longest budget a sync run can ask for.
pub const MAX_SYNC_BUDGET: Duration = Duration::from_millis(100);
/// How long a sync run can overrun its budget before the caller stops
/// waiting.
const SYNC_GRACE: Duration = Duration::from_millis(100);
/// The interrupt budget of an async run.
pub const ASYNC_BUDGET: Duration = Duration::from_secs(10);
/// When the caller stops waiting for an async run.
pub const ASYNC_HARD: Duration = Duration::from_secs(15);
/// The largest source a script can have.
pub const MAX_SOURCE_BYTES: usize = 64 << 10;
/// The largest serialized input of a sync run.
pub const MAX_SYNC_INPUT_BYTES: usize = 64 << 10;
/// The largest serialized input of an async run.
pub const MAX_ASYNC_INPUT_BYTES: usize = 256 << 10;

const MIB: usize = 1 << 20;
const THREADS_PER_POOL: usize = 2;
const QUEUE: usize = 8;
const JS_STACK: usize = 256 << 10;

/// What one run needs. The sandbox adds the time budget, the memory limit
/// and the HTTP client.
#[derive(Debug, Clone)]
pub struct RunRequest {
    /// The ES module source. Its `default` export is called.
    pub source: Arc<str>,
    /// The first argument, deep-frozen.
    pub input: serde_json::Value,
    /// `ctx.secrets` as name to plain value; absent when `None`.
    pub secrets: Option<BTreeMap<String, String>>,
    /// Secret names that can't be read. Reading one from `ctx.secrets`
    /// throws, so only scripts that use it fail.
    pub unreadable_secrets: Vec<String>,
    /// Whether the script gets `ctx.fetch`.
    pub fetch: bool,
    /// The capabilities the script gets as `ctx.<name>`; none when `None`.
    pub capabilities: Option<CapabilityGrant>,
}

/// The pool sizes. [`Default`] is the production setting.
#[derive(Debug, Clone, Copy)]
pub struct SandboxConfig {
    /// Threads in each of the two pools.
    pub threads: usize,
    /// Limits of the sync pool.
    pub sync: PoolLimits,
    /// Limits of the async pool.
    pub async_: PoolLimits,
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            threads: THREADS_PER_POOL,
            sync: PoolLimits { memory: 8 * MIB, stack: JS_STACK, queue: QUEUE },
            async_: PoolLimits { memory: 32 * MIB, stack: JS_STACK, queue: QUEUE },
        }
    }
}

/// Runs scripts in QuickJS. Cloning shares the pools. A pool starts its
/// threads on its first run.
#[derive(Debug, Clone)]
pub struct Sandbox {
    http: Arc<dyn HttpClient>,
    pub(super) sync: SandboxPool,
    pub(super) async_: SandboxPool,
}

impl Sandbox {
    /// A sandbox whose scripts fetch through `http`.
    #[must_use]
    pub fn new(http: Arc<dyn HttpClient>) -> Self {
        Self::with_config(http, SandboxConfig::default())
    }

    /// [`Sandbox::new`] with other pool sizes.
    #[must_use]
    pub fn with_config(http: Arc<dyn HttpClient>, config: SandboxConfig) -> Self {
        Self {
            http,
            sync: SandboxPool::new("sync", config.threads, config.sync),
            async_: SandboxPool::new("async", config.threads, config.async_),
        }
    }

    /// Runs a script of a hook point that blocks a request. `budget` is the
    /// point's time limit, cut to [`MAX_SYNC_BUDGET`]. The caller gets an
    /// answer within `budget` plus 100 ms. Call it from a tokio runtime:
    /// `ctx.fetch` runs on it.
    pub async fn run_sync(&self, req: RunRequest, budget: Duration) -> RunReport {
        let budget = budget.min(MAX_SYNC_BUDGET);
        let lane = Lane { budget, hard: budget + SYNC_GRACE, max_input: MAX_SYNC_INPUT_BYTES };
        self.run(&self.sync, req, lane).await
    }

    /// Runs a script of a background hook point, with a 10 s budget and an
    /// answer within 15 s. Call it from a tokio runtime: `ctx.fetch` runs on
    /// it.
    pub async fn run_async(&self, req: RunRequest) -> RunReport {
        let lane =
            Lane { budget: ASYNC_BUDGET, hard: ASYNC_HARD, max_input: MAX_ASYNC_INPUT_BYTES };
        self.run(&self.async_, req, lane).await
    }

    /// Loads a script and checks that it exports a `default` function,
    /// without calling it.
    ///
    /// # Errors
    ///
    /// The compile error, the load error or the missing export, as text.
    pub async fn check(&self, source: Arc<str>) -> Result<(), String> {
        if source.len() > MAX_SOURCE_BYTES {
            return Err(source_too_big());
        }
        self.sync.check(source).await
    }

    async fn run(&self, pool: &SandboxPool, req: RunRequest, lane: Lane) -> RunReport {
        let Lane { budget, hard, max_input } = lane;
        if req.source.len() > MAX_SOURCE_BYTES {
            return RunReport::failed(RunStatus::Error, source_too_big());
        }
        let input_bytes = match serde_json::to_vec(&req.input) {
            Ok(bytes) => bytes.len(),
            Err(err) => return RunReport::failed(RunStatus::Error, format!("the input: {err}")),
        };
        if input_bytes > max_input {
            let message = format!("the input is over {} KiB", max_input >> 10);
            return RunReport::failed(RunStatus::Error, message);
        }
        let fetch = req
            .fetch
            .then(|| FetchEndpoint::new(Arc::clone(&self.http), tokio::runtime::Handle::current()));
        let capabilities = req
            .capabilities
            .filter(|grant| !grant.capabilities.is_empty())
            .map(|grant| CapabilityEndpoint::new(grant, tokio::runtime::Handle::current()));
        pool.run(Job {
            source: req.source,
            input: req.input,
            budget,
            hard,
            secrets: req.secrets,
            unreadable_secrets: req.unreadable_secrets,
            fetch,
            capabilities,
        })
        .await
    }
}

/// What differs between the sync and the async run.
#[derive(Debug, Clone, Copy)]
struct Lane {
    budget: Duration,
    hard: Duration,
    max_input: usize,
}

fn source_too_big() -> String {
    format!("the script is over {} KiB", MAX_SOURCE_BYTES >> 10)
}
