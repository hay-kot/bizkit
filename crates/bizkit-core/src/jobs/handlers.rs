//! The job kinds and event subscriptions collected during registration.

use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, bail};

use super::bus::EventFanOut;
use super::periodic::PeriodicEntry;
use super::{Event, Job, JobCtx, JobHandler, Lane, MAX_TIMEOUT, Subscriber};

type BoxFuture = Pin<Box<dyn Future<Output = anyhow::Result<()>> + Send>>;

pub(crate) trait ErasedHandler: Send + Sync + fmt::Debug {
    fn run(&self, cx: JobCtx, payload: &str) -> BoxFuture;
}

struct JobAdapter<J, H>(Arc<H>, PhantomData<fn() -> J>);

impl<J: Job, H> fmt::Debug for JobAdapter<J, H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("JobAdapter").field(&J::KIND).finish()
    }
}

impl<J: Job, H: JobHandler<J>> ErasedHandler for JobAdapter<J, H> {
    fn run(&self, cx: JobCtx, payload: &str) -> BoxFuture {
        let handler = Arc::clone(&self.0);
        let job = serde_json::from_str::<J>(payload)
            .with_context(|| format!("decoding a {} payload", J::KIND));
        Box::pin(async move { handler.handle(cx, job?).await })
    }
}

struct SubscriberAdapter<E, S>(Arc<S>, PhantomData<fn() -> E>);

impl<E: Event, S: Subscriber<E>> fmt::Debug for SubscriberAdapter<E, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SubscriberAdapter").field(&E::NAME).field(&S::NAME).finish()
    }
}

impl<E: Event, S: Subscriber<E>> ErasedHandler for SubscriberAdapter<E, S> {
    fn run(&self, cx: JobCtx, payload: &str) -> BoxFuture {
        let subscriber = Arc::clone(&self.0);
        let event = serde_json::from_str::<E>(payload)
            .with_context(|| format!("decoding a {} event", E::NAME));
        Box::pin(async move { subscriber.handle(cx, event?).await })
    }
}

/// The job kind for one subscriber's deliveries of one event.
#[must_use]
pub fn delivery_kind(event: &str, subscriber: &str) -> String {
    format!("event:{event}:{subscriber}")
}

/// How the worker runs one job kind.
#[derive(Debug, Clone)]
pub(crate) struct KindEntry {
    pub(crate) handler: Arc<dyn ErasedHandler>,
    pub(crate) max_attempts: u32,
    pub(crate) lane: Lane,
    pub(crate) timeout: Duration,
}

/// Every job kind and event subscription, collected during registration.
#[derive(Debug, Default)]
pub(crate) struct Handlers {
    pub(crate) by_kind: BTreeMap<String, KindEntry>,
    /// Event name -> delivery kinds.
    pub(crate) subscribers: BTreeMap<&'static str, Vec<String>>,
    /// Periodic handlers by name.
    pub(crate) periodic: BTreeMap<&'static str, PeriodicEntry>,
    /// Extra writers `Bus::publish` calls for every event.
    pub(crate) fan_outs: Vec<Arc<dyn EventFanOut>>,
}

/// Fails unless `module` may use `lane`: the default lane is open to all, any
/// other lane name starts with the module name. Core owns every name.
pub(crate) fn check_lane_owner(
    module: &str,
    is_core: bool,
    lane: Lane,
    what: &str,
) -> anyhow::Result<()> {
    let owned = lane
        .name
        .strip_prefix(module)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '_', '-']));
    if is_core || lane == Lane::DEFAULT || owned {
        return Ok(());
    }
    bail!(
        "module {module} can't use lane {} for {what}: lane names must start with the module name",
        lane.name
    )
}

impl Handlers {
    pub(crate) fn add_job<J: Job, H: JobHandler<J>>(&mut self, handler: H) -> anyhow::Result<()> {
        if self.by_kind.contains_key(J::KIND) {
            bail!("job kind {} is already registered", J::KIND);
        }
        let adapter: Arc<dyn ErasedHandler> =
            Arc::new(JobAdapter::<J, H>(Arc::new(handler), PhantomData));
        let entry = KindEntry {
            handler: adapter,
            max_attempts: J::MAX_ATTEMPTS,
            lane: J::LANE,
            timeout: J::TIMEOUT,
        };
        self.insert(J::KIND.to_owned(), entry)
    }

    pub(crate) fn add_subscriber<E: Event, S: Subscriber<E>>(
        &mut self,
        subscriber: S,
    ) -> anyhow::Result<()> {
        let kind = delivery_kind(E::NAME, S::NAME);
        if self.by_kind.contains_key(&kind) {
            bail!("subscriber {} of {} is already registered", S::NAME, E::NAME);
        }
        let adapter: Arc<dyn ErasedHandler> =
            Arc::new(SubscriberAdapter::<E, S>(Arc::new(subscriber), PhantomData));
        let entry = KindEntry {
            handler: adapter,
            max_attempts: S::MAX_ATTEMPTS,
            lane: S::LANE,
            timeout: S::TIMEOUT,
        };
        self.insert(kind.clone(), entry)?;
        self.subscribers.entry(E::NAME).or_default().push(kind);
        Ok(())
    }

    fn insert(&mut self, kind: String, entry: KindEntry) -> anyhow::Result<()> {
        let KindEntry { lane, timeout, .. } = entry;
        if timeout > MAX_TIMEOUT || timeout.is_zero() {
            bail!(
                "job kind {kind} has timeout {timeout:?}; it must be above zero and at most {MAX_TIMEOUT:?}"
            );
        }
        if lane.concurrency == 0 {
            bail!("lane {} of job kind {kind} has no concurrency", lane.name);
        }
        let known = self.lanes().into_iter().find(|known| known.name == lane.name);
        if known.is_some_and(|known| known != lane) {
            bail!("lane {} is declared with two different concurrencies", lane.name);
        }
        self.by_kind.insert(kind, entry);
        Ok(())
    }

    /// Every lane, the default one first.
    pub(crate) fn lanes(&self) -> Vec<Lane> {
        let mut lanes = vec![Lane::DEFAULT];
        for entry in self.by_kind.values() {
            if !lanes.iter().any(|lane| lane.name == entry.lane.name) {
                lanes.push(entry.lane);
            }
        }
        lanes
    }
}
