//! Writing jobs and event deliveries into a write transaction.

use std::fmt;
use std::sync::Arc;

use anyhow::{Context as _, bail};
use futures::future::BoxFuture;

use super::store::{self, NewJob};
use super::{Event, Handlers, Job};
use crate::db::WriteTx;
use crate::time::{Clock, UnixMillis};

/// Extra work to write when an event is published.
///
/// It goes beyond one delivery per subscriber. Core registers these through
/// `ModuleContext::event_fan_out`; the hook runner uses one to queue a job
/// per script on an async hook point.
pub trait EventFanOut: Send + Sync + fmt::Debug + 'static {
    /// Writes whatever `event` needs into `tx`, usually with [`Bus::enqueue`].
    /// `payload` is the event's JSON. It is called for every published event,
    /// so return early for names you don't care about. An error fails the
    /// publish, and the caller's transaction should roll back.
    fn fan_out<'a>(
        &'a self,
        tx: &'a mut WriteTx,
        event: &'a str,
        payload: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<()>>;
}

/// Writes jobs and event deliveries into a write transaction.
#[derive(Debug, Clone)]
pub struct Bus {
    handlers: Arc<Handlers>,
    clock: Arc<dyn Clock>,
}

/// Options for [`Bus::enqueue`].
#[derive(Debug, Clone, Copy, Default)]
pub struct Enqueue {
    /// Run no earlier than this; default now.
    pub run_at: Option<UnixMillis>,
}

impl Bus {
    pub(crate) const fn new(handlers: Arc<Handlers>, clock: Arc<dyn Clock>) -> Self {
        Self { handlers, clock }
    }

    /// Queues `job` in `tx`. It runs once `tx` commits.
    ///
    /// # Errors
    ///
    /// When no handler is registered for `J::KIND` or the insert fails.
    pub async fn enqueue<J: Job>(
        &self,
        tx: &mut WriteTx,
        job: &J,
        opts: Enqueue,
    ) -> anyhow::Result<i64> {
        let entry = self
            .handlers
            .by_kind
            .get(J::KIND)
            .with_context(|| format!("no handler is registered for job {}", J::KIND))?;
        let payload =
            serde_json::to_string(job).with_context(|| format!("encoding a {} job", J::KIND))?;
        let now = self.clock.now();
        let row = NewJob {
            kind: J::KIND,
            payload: &payload,
            max_attempts: entry.max_attempts,
            run_at: opts.run_at.unwrap_or(now),
        };
        store::insert(tx, row, now).await
    }

    /// Queues one delivery of `event` per subscriber in `tx`, then lets each
    /// registered [`EventFanOut`] write its own rows. Every row commits or
    /// rolls back with `tx`. An event nobody subscribes to or fans out
    /// writes nothing.
    ///
    /// This is the only place an event turns into rows.
    ///
    /// # Errors
    ///
    /// When an insert or a fan-out fails.
    pub async fn publish<E: Event>(&self, tx: &mut WriteTx, event: &E) -> anyhow::Result<()> {
        let kinds = self.handlers.subscribers.get(E::NAME);
        if kinds.is_none() && self.handlers.fan_outs.is_empty() {
            return Ok(());
        }
        let payload = serde_json::to_string(event)
            .with_context(|| format!("encoding a {} event", E::NAME))?;
        let now = self.clock.now();
        for kind in kinds.into_iter().flatten() {
            let Some(entry) = self.handlers.by_kind.get(kind) else {
                bail!("subscriber kind {kind} has no handler");
            };
            let row =
                NewJob { kind, payload: &payload, max_attempts: entry.max_attempts, run_at: now };
            store::insert(tx, row, now).await?;
        }
        for fan_out in &self.handlers.fan_outs {
            fan_out
                .fan_out(tx, E::NAME, &payload)
                .await
                .with_context(|| format!("fanning out a {} event", E::NAME))?;
        }
        Ok(())
    }
}
