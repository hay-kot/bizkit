//! Runs scripts in QuickJS on dedicated OS threads, one fresh runtime per
//! run.
//!
//! The caller always gets an answer by `Job::hard`. The interrupt
//! handler stops ordinary JavaScript at the budget, but native calls such
//! as `Array.prototype.sort` and `JSON.parse` ignore it. When the hard
//! deadline passes on a started run, the pool marks the run abandoned and
//! spawns a replacement thread. The old thread finishes its native call,
//! drops its runtime and exits. The memory limit and the input caps bound
//! how long that takes.

mod fetch;
mod service;
mod stdlib;
mod thread;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::oneshot;

use self::fetch::FetchEndpoint;
pub use self::fetch::{FETCH_TIMEOUT, MAX_FETCHES, MAX_RESPONSE_BYTES};
pub use self::service::{
    ASYNC_BUDGET, ASYNC_HARD, MAX_ASYNC_INPUT_BYTES, MAX_SOURCE_BYTES, MAX_SYNC_BUDGET,
    MAX_SYNC_INPUT_BYTES, RunRequest, Sandbox, SandboxConfig,
};

/// The OS stack of each sandbox thread. QuickJS checks its own, smaller JS
/// stack limit first.
const THREAD_STACK: usize = 8 << 20;
/// The interrupt budget for loading a script in [`SandboxPool::check`].
const CHECK_BUDGET: Duration = Duration::from_secs(1);
/// The most a script's logs can hold.
pub const MAX_LOG_LINES: usize = 50;
/// The longest log line, in characters. Longer lines are cut.
pub const MAX_LOG_CHARS: usize = 500;
/// The largest serialized return value.
pub const MAX_OUTPUT_BYTES: usize = 64 << 10;
/// The longest error message, in characters.
pub const MAX_ERROR_CHARS: usize = 2_000;

/// The limits of one pool.
///
/// Memory also bounds how long an abandoned thread stays busy: on a debug
/// build, a native `sort` of 1e6 values (about 30 MiB) runs for about 0.6 s,
/// and 2e6 values no longer fit in 128 MiB.
#[derive(Debug, Clone, Copy)]
pub struct PoolLimits {
    /// The QuickJS heap limit, in bytes.
    pub memory: usize,
    /// The QuickJS stack limit, in bytes.
    pub stack: usize,
    /// How many runs can wait for a thread. Past it, runs are `Busy`.
    pub queue: usize,
}

/// How a run ended. The names match the `script_runs.status` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStatus {
    /// The script returned.
    Ok,
    /// The script threw, failed to load, or broke a limit.
    Error,
    /// The script ran past its budget or its hard deadline.
    Timeout,
    /// The script returned a value the hook point can't use.
    InvalidOutput,
    /// The queue was full or too many threads were still overrunning.
    Busy,
}

impl RunStatus {
    /// The stored name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Error => "error",
            Self::Timeout => "timeout",
            Self::InvalidOutput => "invalid_output",
            Self::Busy => "busy",
        }
    }
}

/// One script run on a pool.
#[derive(Debug)]
struct Job {
    /// The ES module source. Its `default` export is called.
    source: Arc<str>,
    /// The first argument, deep-frozen.
    input: serde_json::Value,
    /// When the interrupt handler stops the script, from the run's start.
    budget: Duration,
    /// When the caller stops waiting, from the call, queueing included.
    hard: Duration,
    /// `ctx.secrets`; absent when `None`.
    secrets: Option<BTreeMap<String, String>>,
    /// Secret names that don't open with the instance key. Reading one from
    /// `ctx.secrets` throws, so only scripts that use it fail.
    unreadable_secrets: Vec<String>,
    /// `ctx.fetch`; absent when `None`. Its deadline starts with the run.
    fetch: Option<FetchEndpoint>,
}

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReport {
    /// What it ended as.
    pub status: RunStatus,
    /// The returned value; `None` for `undefined` or a failure.
    pub output: Option<serde_json::Value>,
    /// Why it failed.
    pub error: Option<String>,
    /// What it logged, capped at [`MAX_LOG_LINES`].
    pub logs: Vec<String>,
    /// From the call to the answer.
    pub duration: Duration,
}

impl RunReport {
    pub(super) fn failed(status: RunStatus, error: impl Into<String>) -> Self {
        Self {
            status,
            output: None,
            error: Some(error.into()),
            logs: Vec::new(),
            duration: Duration::ZERO,
        }
    }
}

#[derive(Debug)]
enum Work {
    Run(Box<Job>),
    Check(Arc<str>),
}

/// Set by the thread when it takes the task.
const STARTED: u8 = 1;
/// Set by the caller when it stops waiting.
const ABANDONED: u8 = 2;
/// Set by the thread after it sends the report.
const FINISHED: u8 = 4;

/// What the caller finds when it stops waiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GaveUp {
    /// No thread took the task; the thread that does will skip it.
    Queued,
    /// The thread is still running it, and will exit when done.
    Overrunning,
    /// The thread already sent the report and serves on.
    Finished,
}

/// The thread's side, when it takes the task. False when the caller
/// already gave up.
fn take(state: &AtomicU8) -> bool {
    state.fetch_or(STARTED, Ordering::SeqCst) & ABANDONED == 0
}

/// The thread's side, after it sends the report. True when the caller gave
/// up during the run, counted this thread as overrunning and spawned its
/// replacement, so the thread must exit.
fn finish(state: &AtomicU8) -> bool {
    state.fetch_or(FINISHED, Ordering::SeqCst) & ABANDONED != 0
}

/// The caller's side, at the hard deadline.
fn abandon(state: &AtomicU8) -> GaveUp {
    let seen = state.fetch_or(ABANDONED, Ordering::SeqCst);
    if seen & FINISHED != 0 {
        GaveUp::Finished
    } else if seen & STARTED != 0 {
        GaveUp::Overrunning
    } else {
        GaveUp::Queued
    }
}

#[derive(Debug)]
struct Task {
    work: Work,
    /// The handshake bits, set only through [`take`], [`finish`] and
    /// [`abandon`]. Each side uses one `fetch_or`, so when a run ends just
    /// as the caller gives up, exactly one side sees the other's bit.
    state: Arc<AtomicU8>,
    reply: oneshot::Sender<RunReport>,
}

#[derive(Debug)]
struct Shared {
    name: &'static str,
    limits: PoolLimits,
    threads: usize,
    /// Set once the first run has spawned the threads.
    started: Mutex<bool>,
    receiver: Mutex<Receiver<Task>>,
    /// Abandoned threads still finishing a run.
    overrunning: AtomicUsize,
}

/// A fixed set of sandbox threads with a bounded queue.
#[derive(Debug, Clone)]
struct SandboxPool {
    sender: SyncSender<Task>,
    shared: Arc<Shared>,
}

impl SandboxPool {
    /// A pool of `threads` sandbox threads named after `name`. The threads
    /// start with the first run, so an unused pool costs no threads.
    fn new(name: &'static str, threads: usize, limits: PoolLimits) -> Self {
        let (sender, receiver) = mpsc::sync_channel(limits.queue);
        let shared = Arc::new(Shared {
            name,
            limits,
            threads,
            started: Mutex::new(false),
            receiver: Mutex::new(receiver),
            overrunning: AtomicUsize::new(0),
        });
        Self { sender, shared }
    }

    fn ensure_started(&self) -> anyhow::Result<()> {
        let mut started = self.shared.started.lock().unwrap_or_else(PoisonError::into_inner);
        if !*started {
            for _ in 0..self.shared.threads {
                thread::spawn(&self.shared)?;
            }
            *started = true;
        }
        drop(started);
        Ok(())
    }

    #[cfg(test)]
    fn is_started(&self) -> bool {
        *self.shared.started.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs a script. Never blocks the caller's thread, and answers by
    /// `job.hard`: `Timeout` past it, `Busy` at once when the queue is full
    /// or too many abandoned threads are still finishing.
    async fn run(&self, job: Job) -> RunReport {
        let hard = job.hard;
        let start = Instant::now();
        let mut report = self.submit(Work::Run(Box::new(job)), hard).await;
        report.duration = start.elapsed();
        report
    }

    /// Loads a script and checks that it exports a `default` function,
    /// without calling it.
    async fn check(&self, source: Arc<str>) -> Result<(), String> {
        let report = self.submit(Work::Check(source), CHECK_BUDGET * 2).await;
        match report.status {
            RunStatus::Ok => Ok(()),
            RunStatus::Busy => Err("the sandbox is busy; try again".to_owned()),
            RunStatus::Timeout => Err("loading the script took too long".to_owned()),
            RunStatus::Error | RunStatus::InvalidOutput => {
                Err(report.error.unwrap_or_else(|| "the script failed to load".to_owned()))
            }
        }
    }

    async fn submit(&self, work: Work, hard: Duration) -> RunReport {
        if self.shared.overrunning.load(Ordering::SeqCst) >= self.shared.threads * 2 {
            return RunReport::failed(RunStatus::Busy, "too many scripts are overrunning");
        }
        if let Err(err) = self.ensure_started() {
            tracing::warn!(pool = self.shared.name, "starting the sandbox threads: {err:#}");
            return RunReport::failed(RunStatus::Error, "the sandbox could not start");
        }
        let (reply, mut answer) = oneshot::channel();
        let state = Arc::new(AtomicU8::new(0));
        let task = Task { work, state: Arc::clone(&state), reply };
        match self.sender.try_send(task) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                return RunReport::failed(RunStatus::Busy, "the sandbox queue is full");
            }
            Err(TrySendError::Disconnected(_)) => {
                return RunReport::failed(RunStatus::Error, "the sandbox pool is gone");
            }
        }
        match tokio::time::timeout(hard, &mut answer).await {
            Ok(Ok(report)) => report,
            Ok(Err(_)) => RunReport::failed(RunStatus::Error, "the sandbox thread stopped"),
            Err(_) => {
                match abandon(&state) {
                    GaveUp::Finished => {
                        return answer.try_recv().unwrap_or_else(|_| {
                            RunReport::failed(RunStatus::Error, "the sandbox thread stopped")
                        });
                    }
                    GaveUp::Overrunning => {
                        self.shared.overrunning.fetch_add(1, Ordering::SeqCst);
                        if let Err(err) = thread::spawn(&self.shared) {
                            tracing::warn!(
                                pool = self.shared.name,
                                "replacing a sandbox thread: {err:#}"
                            );
                        }
                    }
                    GaveUp::Queued => {}
                }
                RunReport::failed(RunStatus::Timeout, format!("the script ran past {hard:?}"))
            }
        }
    }
}

fn capped(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

#[cfg(test)]
mod service_tests;
#[cfg(test)]
mod tests;
