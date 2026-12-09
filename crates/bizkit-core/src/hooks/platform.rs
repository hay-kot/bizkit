//! The hook API on [`Platform`]: calling sync points, rebuilding async
//! inputs and looking up points and target kinds.

use serde_json::Value;

use super::{
    HookKind, HookPoint, HookTarget, OnFailure, RunStatus, SYNC_GRACE, SyncOutcome, TargetKind,
    TargetResolver,
};
use crate::app::Platform;
use crate::db::{ProjectScope, WriteTx};

/// What a sync call means for the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookResult {
    /// Go on as if no script ran.
    Continue,
    /// The script returned this value, which passed the point's output check.
    Returned(Value),
    /// The point fails closed and the run failed. The caller refuses the
    /// request.
    Rejected {
        /// How the run failed. Never [`RunStatus::Ok`].
        status: RunStatus,
        /// Why, with secrets redacted.
        message: String,
    },
}

impl Platform {
    /// Every declared hook point, in registration order.
    #[must_use]
    pub fn hook_points(&self) -> &[HookPoint] {
        &self.hooks().points
    }

    /// The hook point with this ID.
    #[must_use]
    pub fn hook_point(&self, id: &str) -> Option<&HookPoint> {
        self.hooks().points.iter().find(|point| point.id == id)
    }

    /// The target kind with this ID and its resolver. Scripts use the
    /// resolver to check that an owner exists.
    #[must_use]
    pub fn hook_target_kind(&self, id: &str) -> Option<(&'static TargetKind, &dyn TargetResolver)> {
        self.hooks().kinds.get(id).map(|(kind, resolver)| (*kind, resolver.as_ref()))
    }

    /// Deletes the scripts and their run logs that belong to a deleted
    /// entity, then runs every [`TargetCleanup`](super::TargetCleanup) so other modules drop the
    /// rows that point at it. The module that owns the entity calls it in the
    /// same transaction that deletes the entity, so all of it goes or none.
    ///
    /// # Errors
    ///
    /// When the runner or a cleanup fails to delete.
    pub async fn hook_target_deleted(
        &self,
        tx: &mut WriteTx,
        kind: &TargetKind,
        scope: &ProjectScope,
        entity_id: &str,
    ) -> anyhow::Result<()> {
        let hooks = self.hooks();
        hooks.runner.delete_for_target(tx, scope, kind, entity_id).await?;
        for cleanup in &hooks.cleanups {
            cleanup.target_deleted(tx, scope, kind, entity_id).await?;
        }
        Ok(())
    }

    /// Runs a sync point's script for `target`.
    ///
    /// No script gives [`HookResult::Continue`]. A failed run, a value the
    /// point's output check refuses (counted as
    /// [`RunStatus::InvalidOutput`]) and a runner that takes longer than the
    /// budget plus [`SYNC_GRACE`] (counted as [`RunStatus::Timeout`]) follow
    /// the point's `on_failure`: `Open` gives `Continue`, `Closed` gives
    /// [`HookResult::Rejected`]. An unknown or async `point_id` is a caller
    /// bug: it logs and gives `Continue`.
    pub async fn call_sync_hook(
        &self,
        point_id: &str,
        target: HookTarget,
        input: &Value,
    ) -> HookResult {
        let Some(point) = self.hook_point(point_id) else {
            tracing::warn!(point = point_id, "call_sync_hook on an unknown hook point");
            return HookResult::Continue;
        };
        let HookKind::Sync { budget, output } = point.kind else {
            tracing::warn!(point = point_id, "call_sync_hook on an async hook point");
            return HookResult::Continue;
        };
        let run = self.hooks().runner.run_sync(self, point, target, input);
        let outcome = tokio::time::timeout(budget + SYNC_GRACE, run).await.unwrap_or_else(|_| {
            SyncOutcome::Failed {
                status: RunStatus::Timeout,
                message: "the hook runner missed its deadline".to_owned(),
            }
        });
        let (status, message) = match outcome {
            SyncOutcome::NoScript => return HookResult::Continue,
            SyncOutcome::Returned(value) => match output(&value) {
                Ok(()) => return HookResult::Returned(value),
                Err(message) => (RunStatus::InvalidOutput, message),
            },
            SyncOutcome::Failed { status, message } => (status, message),
        };
        match point.on_failure {
            OnFailure::Open => {
                tracing::warn!(point = point_id, %status, %message, "sync hook failed; continuing");
                HookResult::Continue
            }
            OnFailure::Closed => {
                tracing::warn!(point = point_id, %status, %message, "sync hook failed; rejecting");
                HookResult::Rejected { status, message }
            }
        }
    }

    /// Rebuilds an async point's script input from the event JSON a job
    /// carries, through the point's source. `Ok(None)` when the run should
    /// skip: the source says so, or no async point has this ID.
    ///
    /// # Errors
    ///
    /// When the event doesn't decode, or the source fails.
    pub async fn hook_input(
        &self,
        point_id: &str,
        event_json: &str,
    ) -> anyhow::Result<Option<Value>> {
        match self.hooks().source(point_id) {
            Some(source) => source.input(self, event_json).await,
            None => Ok(None),
        }
    }

    /// Rebuilds an async point's target from the event JSON a job carries,
    /// through the point's source. `Ok(None)` when no async point has this
    /// ID or the source skips the event.
    ///
    /// # Errors
    ///
    /// When the event doesn't decode.
    pub fn hook_target(
        &self,
        point_id: &str,
        event_json: &str,
    ) -> anyhow::Result<Option<HookTarget>> {
        self.hooks().source(point_id).map_or(Ok(None), |source| source.target(event_json))
    }
}
