//! A target-less async hook point that exists only in test builds, so end to
//! end tests can run an async script without a feature module. `POST
//! /__test/hooks/workspaces/{workspace_id}/projects/{project_id}/fire`
//! publishes [`TestEventFired`] with the JSON body as its payload.

use std::future::Future;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Caps, HookKind, HookPoint, HookSource, HookTarget, OnFailure};
use crate::app::Platform;
use crate::db::ProjectScope;
use crate::ids::{ProjectId, WorkspaceId};
use crate::jobs::Event;

/// Published by the test route; the `test.event` point runs scripts for it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestEventFired {
    /// The project the scripts belong to.
    pub scope: ProjectScope,
    /// The script input.
    pub payload: Value,
}

impl Event for TestEventFired {
    const NAME: &'static str = "test.event_fired";
}

fn sample() -> Value {
    json!({ "hello": "world" })
}

/// The point. Scripts on it get the fired payload as their input.
pub(crate) const POINT: HookPoint = HookPoint {
    id: "test.event",
    summary: "Runs for an event a test fires. It exists only in test builds.",
    sample,
    kind: HookKind::Async { event: TestEventFired::NAME },
    target: None,
    caps: Caps { secrets: true, fetch: true },
    on_failure: OnFailure::Open,
    redact_input: &[],
};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Source;

impl HookSource<TestEventFired> for Source {
    fn target(&self, event: &TestEventFired) -> Option<HookTarget> {
        Some(HookTarget { scope: event.scope, entity: None })
    }

    fn input(
        &self,
        _platform: &Platform,
        event: &TestEventFired,
    ) -> impl Future<Output = anyhow::Result<Option<Value>>> + Send {
        std::future::ready(Ok(Some(event.payload.clone())))
    }
}

pub(crate) fn router(platform: Platform) -> Router {
    Router::new()
        .route("/__test/hooks/workspaces/{workspace_id}/projects/{project_id}/fire", post(fire))
        .with_state(platform)
}

async fn fire(
    State(platform): State<Platform>,
    Path((workspace_id, project_id)): Path<(WorkspaceId, ProjectId)>,
    Json(payload): Json<Value>,
) -> StatusCode {
    match publish(&platform, workspace_id, project_id, payload).await {
        Ok(true) => StatusCode::NO_CONTENT,
        Ok(false) => StatusCode::NOT_FOUND,
        Err(err) => {
            tracing::error!("firing a test event: {err:#}");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

/// Publishes the event in one write transaction. `false` when the project
/// isn't in the workspace.
async fn publish(
    platform: &Platform,
    workspace_id: WorkspaceId,
    project_id: ProjectId,
    payload: Value,
) -> anyhow::Result<bool> {
    if !platform.access().project_in_workspace(project_id, workspace_id).await? {
        return Ok(false);
    }
    let event = TestEventFired { scope: ProjectScope::new(workspace_id, project_id), payload };
    let mut tx = platform.db().write().await?;
    platform.bus().publish(&mut tx, &event).await?;
    tx.commit().await?;
    Ok(true)
}
