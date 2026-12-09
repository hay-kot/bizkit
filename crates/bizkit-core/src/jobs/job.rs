//! The traits modules implement to run background work.

use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::app::Platform;

/// A group of job kinds with its own worker loops, so slow kinds can't hold
/// up the rest. Lane names are owned like job kinds: the module's name first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lane {
    /// The lane name, such as `scripts`.
    pub name: &'static str,
    /// How many jobs of this lane run at once.
    pub concurrency: usize,
}

impl Lane {
    /// Where jobs run unless they say otherwise: one at a time.
    pub const DEFAULT: Self = Self { name: "default", concurrency: 1 };
}

/// The longest a job may run. A claimed row stays locked this long, so a
/// longer run could be claimed twice after a restart.
pub const MAX_TIMEOUT: Duration = super::store::LOCK;

/// A unit of background work.
pub trait Job: Serialize + DeserializeOwned + Send + Sync + 'static {
    /// The kind stored in the row, such as `mailing.send`. It starts with the
    /// name of the module that registers the handler.
    const KIND: &'static str;
    /// Attempts before the job goes `dead`.
    const MAX_ATTEMPTS: u32 = 5;
    /// The worker lane the job runs in.
    const LANE: Lane = Lane::DEFAULT;
    /// How long one attempt may run before it fails and retries. At most [`MAX_TIMEOUT`].
    const TIMEOUT: Duration = MAX_TIMEOUT;
}

/// Runs jobs of one kind.
pub trait JobHandler<J: Job>: Send + Sync + 'static {
    /// Runs `job`. An error or panic retries it with backoff.
    fn handle(&self, cx: JobCtx, job: J) -> impl Future<Output = anyhow::Result<()>> + Send;
}

/// Something that happened, delivered to every subscriber as its own job.
pub trait Event: Serialize + DeserializeOwned + Send + Sync + 'static {
    /// The event name, such as `projects.created`.
    const NAME: &'static str;
}

/// Reacts to one event.
pub trait Subscriber<E: Event>: Send + Sync + 'static {
    /// A name unique among the event's subscribers; part of the job kind.
    const NAME: &'static str;
    /// Attempts before the delivery goes `dead`.
    const MAX_ATTEMPTS: u32 = 5;
    /// The worker lane deliveries run in.
    const LANE: Lane = Lane::DEFAULT;
    /// How long one delivery attempt may run. At most [`MAX_TIMEOUT`].
    const TIMEOUT: Duration = MAX_TIMEOUT;
    /// Handles one delivery. An error or panic retries it with backoff.
    fn handle(&self, cx: JobCtx, event: E) -> impl Future<Output = anyhow::Result<()>> + Send;
}

/// What a handler knows about its run.
#[derive(Debug, Clone)]
pub struct JobCtx {
    /// The platform.
    pub platform: Platform,
    /// The row id.
    pub job_id: i64,
    /// This attempt, starting at 1.
    pub attempt: u32,
    /// The request that enqueued the job, if any.
    pub request_id: Option<String>,
}

/// Maintenance work that runs on a schedule, across all workspaces.
///
/// It keeps running while a workspace turns the module's feature off.
pub trait PeriodicHandler: Send + Sync + 'static {
    /// Runs once. An error or panic is logged, and the next run waits a full
    /// interval: a failing handler never retries early.
    fn run(&self, cx: PeriodicCtx) -> impl Future<Output = anyhow::Result<()>> + Send;
}

/// What a periodic handler knows about its run.
#[derive(Debug, Clone)]
pub struct PeriodicCtx {
    /// The platform.
    pub platform: Platform,
    /// The name the handler registered with.
    pub name: &'static str,
}
