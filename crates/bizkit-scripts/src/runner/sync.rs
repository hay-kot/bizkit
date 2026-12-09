//! Sync runs: a script answers inside a request.

use std::sync::Arc;

use bizkit_core::Platform;
use bizkit_core::hooks::{HookKind, HookPoint, HookTarget, RunStatus, SyncOutcome};
use serde_json::Value;

use super::record::{PendingRun, new_run};
use super::{FEATURE, ScriptsRunner, capabilities, secrets, sensitive};
use crate::RunRequest;
use crate::domain::ScriptRunCause;
use crate::store::{self, Owner};

fn failed(status: RunStatus, message: impl Into<String>) -> SyncOutcome {
    SyncOutcome::Failed { status, message: message.into() }
}

impl ScriptsRunner {
    /// Runs the entity's sync script on the point. Nothing here may panic or wait on the write lock: the request
    /// is waiting, and core stops waiting at the budget plus a grace period.
    pub(super) async fn sync(
        &self,
        platform: &Platform,
        point: &HookPoint,
        target: &HookTarget,
        input: &Value,
    ) -> SyncOutcome {
        let HookKind::Sync { budget, output } = point.kind else {
            tracing::warn!(point = point.id, "run_sync on an async hook point");
            return SyncOutcome::NoScript;
        };
        let scope = target.scope;
        match platform.access().feature_enabled(scope.workspace_id(), FEATURE).await {
            Ok(true) => {}
            Ok(false) => return SyncOutcome::NoScript,
            Err(err) => {
                tracing::error!(point = point.id, "reading the scripts feature toggle: {err:#}");
                return failed(RunStatus::Error, "the scripts feature could not be read");
            }
        }
        let Some(kind) = point.target else { return SyncOutcome::NoScript };
        let owner = Owner { kind: kind.id, id: &target.entity };
        let script = match store::sync_script(platform.db(), &scope, owner, point.id).await {
            Ok(Some(script)) => script,
            Ok(None) => return SyncOutcome::NoScript,
            Err(err) => {
                tracing::error!(point = point.id, "finding the sync script: {err:#}");
                return failed(RunStatus::Error, "the script could not be loaded");
            }
        };
        let loaded = if point.caps.secrets {
            match secrets::load(platform, &scope).await {
                Ok(loaded) => loaded,
                Err(err) => {
                    tracing::error!(point = point.id, "loading secrets: {err:#}");
                    return failed(RunStatus::Error, "the project's secrets could not be loaded");
                }
            }
        } else {
            secrets::Loaded::default()
        };
        let capabilities = match capabilities::grant(platform, point, target).await {
            Ok(grant) => grant,
            Err(err) => {
                tracing::error!(point = point.id, "loading script capabilities: {err:#}");
                return failed(RunStatus::Error, "the script capabilities could not be loaded");
            }
        };
        let request = RunRequest {
            source: Arc::from(script.source),
            input: input.clone(),
            secrets: point.caps.secrets.then_some(loaded.values),
            unreadable_secrets: loaded.unreadable,
            fetch: false,
            capabilities,
        };
        let mut report = self.sandbox(platform).run_sync(request, budget).await;
        if report.status == RunStatus::Ok
            && let Err(message) = output(report.output.as_ref().unwrap_or(&Value::Null))
        {
            report.status = RunStatus::InvalidOutput;
            report.error = Some(message);
        }
        let mut pending =
            PendingRun { scope, run: new_run(script.id, (ScriptRunCause::Sync, None), &report) };
        // The verdict keeps its output; the error also reaches the caller, so
        // it is scrubbed there too.
        if let Some(redactor) = sensitive::redactor(point, input) {
            sensitive::scrub(&redactor, &mut pending);
            report.error.clone_from(&pending.run.error);
        }
        self.record_later(pending);
        if report.status == RunStatus::Ok {
            SyncOutcome::Returned(report.output.unwrap_or(Value::Null))
        } else {
            failed(report.status, report.error.unwrap_or_else(|| "the script failed".to_owned()))
        }
    }

    /// Hands the record to the writer task. When it is behind, the record is
    /// dropped: the verdict matters more than its log line.
    fn record_later(&self, pending: PendingRun) {
        let Some(recorder) = self.shared.recorder.get() else { return };
        if let Err(err) = recorder.try_send(pending) {
            tracing::warn!("dropping a sync script run record: {err}");
        }
    }
}
