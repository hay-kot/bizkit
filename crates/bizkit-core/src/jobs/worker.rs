//! The worker: claims due rows and runs their handlers.

use std::ops::AddAssign;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt as _;
use tokio_util::sync::CancellationToken;

use super::store::{self, Claimed, LaneClaim};
use super::{Handlers, JobCtx, Lane};
use crate::app::Platform;
use crate::time::UnixMillis;

/// The first idle poll. Each idle poll after it waits twice as long, up to
/// `MAX_POLL`. Same-process jobs wake the loops at once; the poll only finds
/// rows another process wrote (such as `bizkit dev seed-demo`), so they wait
/// at most `MAX_POLL`.
const POLL: Duration = Duration::from_secs(1);
const MAX_POLL: Duration = Duration::from_secs(8);
/// How often the periodic loop checks for a due handler.
const PERIODIC_POLL: Duration = Duration::from_secs(5);
/// How often the housekeeping loop deletes old done jobs.
const CLEANUP_EVERY: Duration = Duration::from_hours(1);
const MAX_BACKOFF_SECS: u64 = 60 * 60;
const KEEP_DONE: Duration = Duration::from_hours(7 * 24);
/// How long a job in flight may keep running once shutdown starts. After
/// that the worker puts it back in the queue so the next start runs it.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(20);

/// Runs queued jobs. Each lane gets its own loops, so a slow lane never holds
/// up the default one, which runs one job at a time.
#[derive(Debug, Clone)]
pub struct Worker {
    pub(super) inner: Arc<Inner>,
}

#[derive(Debug)]
pub(super) struct Inner {
    pub(super) platform: Platform,
    pub(super) handlers: Arc<Handlers>,
    lanes: Vec<LaneClaim>,
    pub(super) grace: Duration,
}

/// What a drain did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunStats {
    /// Jobs that succeeded.
    pub done: u32,
    /// Jobs that failed and were requeued.
    pub retried: u32,
    /// Jobs that failed for the last time, or had no handler.
    pub dead: u32,
    /// Periodic handlers that ran, whether they succeeded or failed.
    pub periodic: u32,
}

impl AddAssign<Outcome> for RunStats {
    fn add_assign(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Done => self.done += 1,
            Outcome::Retried => self.retried += 1,
            Outcome::Dead => self.dead += 1,
            Outcome::Released => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Done,
    Retried,
    Dead,
    /// Shutdown interrupted the job and it went back to the queue.
    Released,
}

impl Worker {
    pub(crate) fn new(platform: Platform, handlers: Arc<Handlers>) -> Self {
        let lanes = handlers
            .lanes()
            .into_iter()
            .map(|lane| {
                let default = lane == Lane::DEFAULT;
                let kinds: Vec<&str> =
                    handlers
                        .by_kind
                        .iter()
                        .filter(|(_, entry)| {
                            if default { entry.lane != Lane::DEFAULT } else { entry.lane == lane }
                        })
                        .map(|(kind, _)| kind.as_str())
                        .collect();
                let kinds = serde_json::Value::from(kinds).to_string();
                LaneClaim { lane, kinds, default }
            })
            .collect();
        Self { inner: Arc::new(Inner { platform, handlers, lanes, grace: SHUTDOWN_GRACE }) }
    }

    /// Changes the shutdown grace of a worker nothing else holds yet.
    #[cfg(test)]
    pub(super) fn with_grace(mut self, grace: Duration) -> Self {
        if let Some(inner) = Arc::get_mut(&mut self.inner) {
            inner.grace = grace;
        }
        self
    }

    /// Runs jobs until `shutdown` fires, then returns once the jobs in flight
    /// finish. A job still running 20 s after `shutdown` goes back to the
    /// queue, and its attempt doesn't count. Each lane runs `concurrency`
    /// loops. Loops wake on commits that queued jobs, and poll for rows other
    /// processes wrote: every second after work, backing off to every
    /// `MAX_POLL` while idle. One loop also deletes done jobs older than
    /// 7 days, at most once an hour. A separate loop runs periodic handlers
    /// when they come due.
    pub async fn run(&self, shutdown: CancellationToken) {
        if let Err(err) = self.requeue_stale().await {
            tracing::error!(error = format!("{err:#}"), "requeuing stale jobs");
        }
        let mut loops = tokio::task::JoinSet::new();
        for (lane, claim) in self.inner.lanes.iter().enumerate() {
            for slot in 0..claim.lane.concurrency {
                let worker = self.clone();
                let shutdown = shutdown.clone();
                // Only one loop cleans up, so idle loops don't add write transactions.
                let housekeeping = lane == 0 && slot == 0;
                loops.spawn(async move { worker.lane_loop(lane, housekeeping, shutdown).await });
            }
        }
        if !self.inner.handlers.periodic.is_empty() {
            let worker = self.clone();
            let shutdown = shutdown.clone();
            loops.spawn(async move { worker.periodic_loop(shutdown).await });
        }
        while loops.join_next().await.is_some() {}
    }

    /// Runs due periodic handlers. It has its own loop so a slow handler
    /// never holds up the default lane.
    async fn periodic_loop(&self, shutdown: CancellationToken) {
        while !shutdown.is_cancelled() {
            if let Err(err) = self.run_periodic_due(Some(&shutdown)).await {
                tracing::error!(error = format!("{err:#}"), "running periodic handlers");
            }
            tokio::select! {
                () = shutdown.cancelled() => break,
                () = tokio::time::sleep(PERIODIC_POLL) => {}
            }
        }
    }

    async fn lane_loop(&self, lane: usize, housekeeping: bool, shutdown: CancellationToken) {
        let Some(lane) = self.inner.lanes.get(lane) else { return };
        let mut wake = self.inner.platform.db().wake();
        let mut idle = IdlePoll::default();
        let mut cleanup = Cleanup::default();
        while !shutdown.is_cancelled() {
            wake.borrow_and_update();
            match self.tick(lane, Some(&shutdown)).await {
                Ok(Some(_)) => {
                    idle.reset();
                    continue;
                }
                Ok(None) if housekeeping && cleanup.due(self.now()) => {
                    if let Err(err) = self.sweep().await {
                        tracing::warn!(error = format!("{err:#}"), "deleting old jobs");
                    }
                }
                Ok(None) => {}
                Err(err) => tracing::error!(error = format!("{err:#}"), "running a job"),
            }
            tokio::select! {
                () = shutdown.cancelled() => break,
                _ = wake.changed() => idle.reset(),
                () = tokio::time::sleep(idle.next()) => {}
            }
        }
    }

    /// Runs every job that is due now in every lane, one at a time, then each
    /// periodic handler that is due, and returns what happened. Jobs that fail and come due later, such as a
    /// retry after its backoff, wait for a later call. Tests use it instead
    /// of the background loops.
    ///
    /// # Errors
    ///
    /// When claiming or finishing a job fails. Job failures are counted, not returned.
    pub async fn run_due(&self) -> anyhow::Result<RunStats> {
        let mut stats = RunStats::default();
        loop {
            let mut ran = false;
            for lane in &self.inner.lanes {
                while let Some(outcome) = self.tick(lane, None).await? {
                    stats += outcome;
                    ran = true;
                }
            }
            if !ran {
                stats.periodic += self.run_periodic_due(None).await?;
                return Ok(stats);
            }
        }
    }

    pub(super) fn now(&self) -> UnixMillis {
        self.inner.platform.now()
    }

    async fn requeue_stale(&self) -> anyhow::Result<()> {
        let mut tx = self.inner.platform.db().write().await?;
        let count = store::requeue_stale(&mut tx, self.now()).await?;
        tx.commit().await?;
        if count > 0 {
            tracing::warn!(count, "requeued jobs a stopped worker left running");
        }
        Ok(())
    }

    /// Deletes done jobs older than 7 days.
    pub(super) async fn sweep(&self) -> anyhow::Result<u64> {
        let cutoff = self.now().minus(KEEP_DONE);
        let mut tx = self.inner.platform.db().write().await?;
        let deleted = store::delete_done_before(&mut tx, cutoff).await?;
        tx.commit().await?;
        Ok(deleted)
    }

    async fn claim(&self, lane: &LaneClaim) -> anyhow::Result<Option<Claimed>> {
        let now = self.now();
        if !store::has_due(self.inner.platform.db().read(), lane, now).await? {
            return Ok(None);
        }
        let mut tx = self.inner.platform.db().write().await?;
        let claimed = store::claim(&mut tx, lane, now).await?;
        tx.commit().await?;
        Ok(claimed)
    }

    async fn tick(
        &self,
        lane: &LaneClaim,
        shutdown: Option<&CancellationToken>,
    ) -> anyhow::Result<Option<Outcome>> {
        let Some(job) = self.claim(lane).await? else { return Ok(None) };
        let Some(entry) = self.inner.handlers.by_kind.get(&job.kind) else {
            let missing = anyhow::anyhow!("no handler for job kind {}", job.kind);
            return self.finish(&job, Err(missing), false).await.map(Some);
        };
        let cx = JobCtx {
            platform: self.inner.platform.clone(),
            job_id: job.id,
            attempt: u32::try_from(job.attempts).unwrap_or(u32::MAX),
            request_id: job.request_id.clone(),
        };
        let run = AssertUnwindSafe(entry.handler.run(cx, &job.payload)).catch_unwind();
        let run = tokio::time::timeout(entry.timeout, run);
        let interrupted = async {
            match shutdown {
                Some(token) => {
                    token.cancelled().await;
                    tokio::time::sleep(self.inner.grace).await;
                }
                None => std::future::pending().await,
            }
        };
        let result = tokio::select! {
            ran = run => match ran {
                Ok(Ok(result)) => result,
                Ok(Err(panic)) => {
                    Err(anyhow::anyhow!("handler panicked: {}", panic_message(&*panic)))
                }
                Err(_) => Err(anyhow::anyhow!("timed out after {:?}", entry.timeout)),
            },
            () = interrupted => return self.release(&job).await.map(Some),
        };
        self.finish(&job, result, true).await.map(Some)
    }

    async fn release(&self, job: &Claimed) -> anyhow::Result<Outcome> {
        let mut tx = self.inner.platform.db().write().await?;
        store::release(&mut tx, job.id, self.now()).await?;
        tx.commit().await?;
        tracing::warn!(job_id = job.id, kind = %job.kind, "shutdown interrupted a job; it will run again");
        Ok(Outcome::Released)
    }

    async fn finish(
        &self,
        job: &Claimed,
        result: anyhow::Result<()>,
        known: bool,
    ) -> anyhow::Result<Outcome> {
        let now = self.now();
        let mut tx = self.inner.platform.db().write().await?;
        let outcome = match result {
            Ok(()) => {
                store::mark_done(&mut tx, job.id, now).await?;
                Outcome::Done
            }
            Err(err) => {
                let message = format!("{err:#}");
                if !known || job.attempts >= job.max_attempts {
                    tracing::error!(job_id = job.id, kind = %job.kind, attempts = job.attempts, error = %message, "job is dead");
                    store::mark_dead(&mut tx, job.id, &message, now).await?;
                    Outcome::Dead
                } else {
                    let run_at = now.plus(backoff(job.attempts));
                    tracing::warn!(job_id = job.id, kind = %job.kind, attempts = job.attempts, error = %message, "job failed; retrying");
                    store::requeue_failed(&mut tx, job.id, &message, run_at, now).await?;
                    Outcome::Retried
                }
            }
        };
        tx.commit().await?;
        Ok(outcome)
    }
}

/// How long an idle loop sleeps before it polls again: `POLL`, doubling on
/// each idle poll up to `MAX_POLL`, and back to `POLL` after work or a wake.
#[derive(Debug, Default)]
struct IdlePoll {
    polls: u32,
}

impl IdlePoll {
    fn next(&mut self) -> Duration {
        let wait = POLL.saturating_mul(2_u32.saturating_pow(self.polls)).min(MAX_POLL);
        self.polls = self.polls.saturating_add(1).min(8);
        wait
    }

    const fn reset(&mut self) {
        self.polls = 0;
    }
}

/// When the housekeeping loop next deletes old done jobs: at its first idle
/// tick, then at most once per `CLEANUP_EVERY`.
#[derive(Debug, Default)]
struct Cleanup {
    next: Option<UnixMillis>,
}

impl Cleanup {
    fn due(&mut self, now: UnixMillis) -> bool {
        if self.next.is_some_and(|next| now < next) {
            return false;
        }
        self.next = Some(now.plus(CLEANUP_EVERY));
        true
    }
}

/// `min(2^attempts s, 1 h)`.
fn backoff(attempts: i64) -> Duration {
    let exponent = u32::try_from(attempts.clamp(0, 12)).unwrap_or(12);
    Duration::from_secs(2_u64.pow(exponent).min(MAX_BACKOFF_SECS))
}

pub(super) fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_doubles_and_caps() {
        assert_eq!(backoff(1), Duration::from_secs(2), "first retry");
        assert_eq!(backoff(3), Duration::from_secs(8), "third retry");
        assert_eq!(backoff(40), Duration::from_secs(MAX_BACKOFF_SECS), "capped at an hour");
    }

    #[test]
    fn idle_polls_back_off_and_reset() {
        let mut idle = IdlePoll::default();
        let waits: Vec<u64> = (0..6).map(|_| idle.next().as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 8, 8], "doubling up to MAX_POLL");
        idle.reset();
        assert_eq!(idle.next(), POLL, "back to the first poll after work");
    }

    #[test]
    fn cleanup_runs_once_per_interval() {
        let start = UnixMillis(1_700_000_000_000);
        let mut cleanup = Cleanup::default();
        assert!(cleanup.due(start), "at the first idle tick");
        assert!(!cleanup.due(start.plus(Duration::from_secs(1))), "not on the next tick");
        assert!(!cleanup.due(start.plus(Duration::from_mins(59))), "not before an hour");
        assert!(cleanup.due(start.plus(CLEANUP_EVERY)), "an hour later");
        assert!(
            !cleanup.due(start.plus(CLEANUP_EVERY + Duration::from_secs(1))),
            "then waits again"
        );
    }
}
