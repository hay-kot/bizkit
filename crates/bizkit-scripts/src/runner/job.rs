//! The `scripts.run` job: one script, one event.

use std::sync::Arc;
use std::time::Duration;

use anyhow::bail;
use bizkit_core::db::ProjectScope;
use bizkit_core::jobs::{Job, JobCtx, JobHandler, Lane};
use serde::{Deserialize, Serialize};

use super::ScriptsRunner;
use super::capabilities;
use super::record::{new_run, record_now};
use super::secrets;
use crate::RunRequest;
use crate::domain::{ScriptId, ScriptRunCause};
use crate::store;

/// Scripts get their own lane, so a slow fetch never holds up other jobs.
const LANE: Lane = Lane { name: "scripts", concurrency: 2 };

/// Runs one script for one event. The payload holds references only: the
/// script's input is rebuilt from the event when the job runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RunScript {
    /// The script.
    pub script_id: ScriptId,
    /// Its project.
    pub scope: ProjectScope,
    /// The hook point.
    pub point: String,
    /// The event as published.
    pub event_json: String,
}

impl Job for RunScript {
    const KIND: &'static str = "scripts.run";
    const MAX_ATTEMPTS: u32 = 3;
    const LANE: Lane = LANE;
    // The sandbox answers within 15 s; the rest is loading and recording.
    const TIMEOUT: Duration = Duration::from_secs(30);
}

impl JobHandler<RunScript> for ScriptsRunner {
    /// A script that was deleted or disabled since the event is skipped. A
    /// run that does not end `ok` fails the job, so it retries; each attempt
    /// records its own run.
    async fn handle(&self, cx: JobCtx, job: RunScript) -> anyhow::Result<()> {
        let platform = &cx.platform;
        let RunScript { script_id, scope, point: point_id, event_json } = job;
        let Some(script) = store::get_runnable(platform.db(), &scope, script_id).await? else {
            return Ok(());
        };
        let Some(point) = platform.hook_point(&point_id) else {
            tracing::warn!(point = point_id, "a script job names an unknown hook point");
            return Ok(());
        };
        let Some(input) = platform.hook_input(&point_id, &event_json).await? else {
            return Ok(());
        };
        let Some(target) = platform.hook_target(&point_id, &event_json)? else {
            return Ok(());
        };
        let capabilities = capabilities::grant(platform, point, &target).await?;
        let loaded = if point.caps.secrets {
            secrets::load(platform, &scope).await?
        } else {
            secrets::Loaded::default()
        };
        let request = RunRequest {
            source: Arc::from(script.source),
            input,
            secrets: point.caps.secrets.then_some(loaded.values),
            unreadable_secrets: loaded.unreadable,
            fetch: point.caps.fetch,
            capabilities,
        };
        let report = self.sandbox(platform).run_async(request).await;
        let run = new_run(script_id, (ScriptRunCause::Event, Some(cx.attempt)), &report);
        record_now(platform, &scope, &run).await?;
        if report.status == crate::RunStatus::Ok {
            return Ok(());
        }
        bail!(
            "script {script_id} ended {}: {}",
            report.status,
            report.error.as_deref().unwrap_or("no error recorded")
        )
    }
}
