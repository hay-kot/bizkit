//! Writing run records.

use bizkit_core::Platform;
use bizkit_core::db::ProjectScope;
use tokio::sync::mpsc;

use crate::RunReport;
use crate::domain::{NewRun, ScriptId, ScriptRunCause};
use crate::store;

/// How many sync run records can wait for the writer. A request must not
/// wait on a record, so past this the record is dropped.
pub(super) const QUEUE: usize = 256;

#[derive(Debug)]
pub(super) struct PendingRun {
    pub(super) scope: ProjectScope,
    pub(super) run: NewRun,
}

/// The run record for a report. The sandbox already redacted its text.
pub(super) fn new_run(
    script_id: ScriptId,
    (cause, attempt): (ScriptRunCause, Option<u32>),
    report: &RunReport,
) -> NewRun {
    NewRun {
        script_id,
        cause,
        status: report.status,
        attempt,
        duration_ms: i64::try_from(report.duration.as_millis()).unwrap_or(i64::MAX),
        error: report.error.clone(),
        logs: report.logs.clone(),
        output: report.output.clone(),
    }
}

/// Stores a run in its own write transaction. A script deleted since the run
/// started leaves nothing to record.
pub(super) async fn record_now(
    platform: &Platform,
    scope: &ProjectScope,
    run: &NewRun,
) -> anyhow::Result<()> {
    let mut tx = platform.db().write().await?;
    store::record_run(&mut tx, scope, run, platform.now()).await?;
    tx.commit().await
}

/// Writes queued records one at a time, in the order they arrived, until
/// shutdown. Records still queued at shutdown are written before it ends.
pub(super) async fn write_in_order(platform: Platform, mut receiver: mpsc::Receiver<PendingRun>) {
    let shutdown = platform.shutdown_token();
    loop {
        tokio::select! {
            pending = receiver.recv() => {
                let Some(pending) = pending else { return };
                write(&platform, &pending).await;
            }
            () = shutdown.cancelled() => break,
        }
    }
    while let Ok(pending) = receiver.try_recv() {
        write(&platform, &pending).await;
    }
}

async fn write(platform: &Platform, pending: &PendingRun) {
    if let Err(err) = record_now(platform, &pending.scope, &pending.run).await {
        tracing::warn!(script = %pending.run.script_id, "recording a script run: {err:#}");
    }
}
