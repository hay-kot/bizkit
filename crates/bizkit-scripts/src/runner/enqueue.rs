//! Queues one `scripts.run` job per script an async event matches.

use anyhow::Context as _;
use bizkit_core::db::WriteTx;
use bizkit_core::hooks::{HookPoint, HookTarget};
use bizkit_core::jobs::Enqueue;

use super::{FEATURE, RunScript, ScriptsRunner};
use crate::store;

impl ScriptsRunner {
    /// Runs inside the publisher's transaction. The feature check reads
    /// committed state, which is what an admin's toggle is by the time it
    /// matters.
    pub(super) async fn queue_jobs(
        &self,
        tx: &mut WriteTx,
        point: &HookPoint,
        target: &HookTarget,
        event_json: &str,
    ) -> anyhow::Result<()> {
        let platform =
            self.shared.platform.get().context("the scripts runner ran before startup")?;
        let workspace_id = target.scope.workspace_id();
        if !platform.access().feature_enabled(workspace_id, FEATURE).await? {
            return Ok(());
        }
        let ids = store::enabled_ids(&mut **tx, &target.scope, point.id, target.entity.as_deref())
            .await?;
        for script_id in ids {
            let job = RunScript {
                script_id,
                scope: target.scope,
                point: point.id.to_owned(),
                event_json: event_json.to_owned(),
            };
            platform.bus().enqueue(tx, &job, Enqueue::default()).await?;
        }
        Ok(())
    }
}
