//! The runner that executes scripts, and the default that runs none.

use std::fmt;

use async_trait::async_trait;
use futures::future::BoxFuture;
use serde_json::Value;

use super::{HookPoint, HookTarget, RunStatus, TargetKind};
use crate::app::Platform;
use crate::db::{ProjectScope, WriteTx};

/// What a runner reports for a sync call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncOutcome {
    /// No enabled script is attached.
    NoScript,
    /// The script returned this value.
    Returned(Value),
    /// The run failed. `status` is never [`RunStatus::Ok`].
    Failed {
        /// How it failed.
        status: RunStatus,
        /// Why, with secrets redacted.
        message: String,
    },
}

/// Runs scripts. At most one module provides it, through
/// `ModuleContext::hook_runner`.
#[async_trait]
pub trait HookRunner: Send + Sync + fmt::Debug + 'static {
    /// Runs the sync script for `target` on `point`, if one is attached. It
    /// must answer within the point's budget plus its own sandbox overhead.
    async fn run_sync(
        &self,
        platform: &Platform,
        point: &HookPoint,
        target: HookTarget,
        input: &Value,
    ) -> SyncOutcome;

    /// Queues one job per matching async script for `target` on `point`.
    /// `event_json` is the event as published; the job rebuilds its input
    /// from it with `Platform::hook_input`.
    ///
    /// Core calls it inside the publisher's transaction, so the jobs commit
    /// or roll back with the change that caused the event. An error fails
    /// the publish.
    fn enqueue<'a>(
        &'a self,
        tx: &'a mut WriteTx,
        point: &'a HookPoint,
        target: &'a HookTarget,
        event_json: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<()>>;

    /// Deletes every script of one entity, and their runs. Core calls it
    /// inside the transaction that deletes the entity.
    fn delete_for_target<'a>(
        &'a self,
        tx: &'a mut WriteTx,
        scope: &'a ProjectScope,
        kind: &'a TargetKind,
        entity_id: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<()>>;
}

/// The runner when no module provides one: no scripts, ever.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoHooks;

#[async_trait]
impl HookRunner for NoHooks {
    async fn run_sync(
        &self,
        _platform: &Platform,
        _point: &HookPoint,
        _target: HookTarget,
        _input: &Value,
    ) -> SyncOutcome {
        SyncOutcome::NoScript
    }

    fn enqueue<'a>(
        &'a self,
        _tx: &'a mut WriteTx,
        _point: &'a HookPoint,
        _target: &'a HookTarget,
        _event_json: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(std::future::ready(Ok(())))
    }

    fn delete_for_target<'a>(
        &'a self,
        _tx: &'a mut WriteTx,
        _scope: &'a ProjectScope,
        _kind: &'a TargetKind,
        _entity_id: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(std::future::ready(Ok(())))
    }
}
