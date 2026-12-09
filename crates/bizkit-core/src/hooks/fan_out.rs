//! The fan-out that turns an event on an async point into script jobs.

use std::sync::Arc;

use futures::future::BoxFuture;

use super::Hooks;
use crate::db::WriteTx;
use crate::jobs::EventFanOut;

/// Runs inside every `Bus::publish`. For an event that has an async point it
/// finds the target and asks the runner to queue the jobs, in the
/// publisher's transaction. Other events write nothing.
#[derive(Debug)]
pub(crate) struct HookFanOut {
    hooks: Arc<Hooks>,
}

impl HookFanOut {
    pub(crate) const fn new(hooks: Arc<Hooks>) -> Self {
        Self { hooks }
    }
}

impl EventFanOut for HookFanOut {
    fn fan_out<'a>(
        &'a self,
        tx: &'a mut WriteTx,
        event: &'a str,
        payload: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let Some((point, source)) = self.hooks.async_point(event) else { return Ok(()) };
            let Some(target) = source.target(payload)? else { return Ok(()) };
            target.check_entity(point);
            self.hooks.runner.enqueue(tx, point, &target, payload).await
        })
    }
}
