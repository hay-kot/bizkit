//! The hook runner: queues a job per matching async script, runs sync
//! scripts inside the request, and records every run.

mod capabilities;
mod enqueue;
mod job;
mod record;
mod secrets;
mod sensitive;
mod stub_http;
mod sync;
mod testing;

use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use bizkit_core::Platform;
use bizkit_core::db::{ProjectScope, WriteTx};
use bizkit_core::hooks::{HookPoint, HookRunner, HookTarget, SyncOutcome, TargetKind};
use futures::future::BoxFuture;
use serde_json::Value;
use tokio::sync::mpsc;

pub(crate) use self::job::RunScript;
use self::record::PendingRun;
use crate::{Sandbox, store};

/// The feature name of this module, which admins turn on and off per
/// workspace.
pub(crate) const FEATURE: &str = "scripts";

#[derive(Debug, Default)]
struct Shared {
    /// Set at startup. `HookRunner::enqueue` has no platform argument, and
    /// registration must not need one.
    platform: OnceLock<Platform>,
    /// Built on first use so registration spawns nothing.
    sandbox: OnceLock<Sandbox>,
    recorder: OnceLock<mpsc::Sender<PendingRun>>,
}

/// Runs scripts for every hook point. Clones share one sandbox.
#[derive(Debug, Clone, Default)]
pub(crate) struct ScriptsRunner {
    shared: Arc<Shared>,
}

impl ScriptsRunner {
    /// Keeps the platform and starts the task that writes sync run records.
    pub(crate) fn start(&self, platform: &Platform) {
        if self.shared.platform.set(platform.clone()).is_err() {
            return;
        }
        let (sender, receiver) = mpsc::channel(record::QUEUE);
        tokio::spawn(record::write_in_order(platform.clone(), receiver));
        if self.shared.recorder.set(sender).is_err() {
            tracing::warn!("the scripts run recorder started twice");
        }
    }

    /// The sandbox, built from the platform's HTTP client on first use.
    pub(crate) fn sandbox(&self, platform: &Platform) -> &Sandbox {
        self.shared.sandbox.get_or_init(|| Sandbox::new(Arc::clone(platform.http())))
    }
}

#[async_trait]
impl HookRunner for ScriptsRunner {
    async fn run_sync(
        &self,
        platform: &Platform,
        point: &HookPoint,
        target: HookTarget,
        input: &Value,
    ) -> SyncOutcome {
        self.sync(platform, point, &target, input).await
    }

    fn enqueue<'a>(
        &'a self,
        tx: &'a mut WriteTx,
        point: &'a HookPoint,
        target: &'a HookTarget,
        event_json: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(self.queue_jobs(tx, point, target, event_json))
    }

    fn delete_for_target<'a>(
        &'a self,
        tx: &'a mut WriteTx,
        scope: &'a ProjectScope,
        kind: &'a TargetKind,
        entity_id: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let owner = store::Owner { kind: kind.id, id: entity_id };
            store::delete_for_owner(tx, scope, owner).await?;
            Ok(())
        })
    }
}
