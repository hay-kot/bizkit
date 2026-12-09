//! An async hook point that exists only in test builds, so end to end tests
//! can run an async script without a feature module. Its target kind
//! `test.thing` is the project itself: a thing's ID is its project's ID. `POST
//! /__test/hooks/workspaces/{workspace_id}/projects/{project_id}/fire`
//! publishes [`TestEventFired`] for the project's thing, with the JSON body
//! as its payload.

use std::future::Future;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use async_trait::async_trait;

use super::{
    Caps, HookDocs, HookKind, HookPoint, HookSource, HookTarget, OnFailure, TargetEntity,
    TargetKind, TargetResolver,
};
use crate::app::Platform;
use crate::db::{ProjectScope, WorkspaceScope};
use crate::ids::{ProjectId, WorkspaceId};
use crate::jobs::Event;

/// Published by the test route; the `test.event` point runs scripts for it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestEventFired {
    /// The project the scripts belong to.
    pub scope: ProjectScope,
    /// The thing the event is for: the project ID.
    pub entity: String,
    /// The script input.
    pub payload: Value,
}

impl Event for TestEventFired {
    const NAME: &'static str = "test.event_fired";
}

fn sample() -> Value {
    json!({ "hello": "world" })
}

/// The kind of entity that owns scripts on the test point.
pub(crate) static THING: TargetKind =
    TargetKind { id: "test.thing", noun: "thing", plural: "things" };

/// Finds the project of a workspace by ID and calls it a thing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ThingResolver;

#[async_trait]
impl TargetResolver for ThingResolver {
    async fn find(
        &self,
        platform: &Platform,
        scope: &WorkspaceScope,
        ids: &[String],
    ) -> anyhow::Result<Vec<TargetEntity>> {
        let mut found = Vec::new();
        for id in ids {
            let Ok(project_id) = id.parse::<ProjectId>() else { continue };
            if platform.access().project_in_workspace(project_id, scope.workspace_id()).await? {
                found.push(TargetEntity { id: project_id.to_string(), project_id });
            }
        }
        Ok(found)
    }
}

/// The point. Scripts on it get the fired payload as their input.
pub(crate) const POINT: HookPoint = HookPoint {
    id: "test.event",
    summary: "Runs for an event a test fires. It exists only in test builds.",
    sample,
    kind: HookKind::Async { event: TestEventFired::NAME },
    target: Some(&THING),
    caps: Caps { secrets: true, fetch: true },
    on_failure: OnFailure::Open,
    redact_input: &[],
    docs: HookDocs::NONE,
};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Source;

impl HookSource<TestEventFired> for Source {
    fn target(&self, event: &TestEventFired) -> Option<HookTarget> {
        Some(HookTarget { scope: event.scope, entity: event.entity.clone() })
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
    let event = TestEventFired {
        scope: ProjectScope::new(workspace_id, project_id),
        entity: project_id.to_string(),
        payload,
    };
    let mut tx = platform.db().write().await?;
    platform.bus().publish(&mut tx, &event).await?;
    tx.commit().await?;
    Ok(true)
}
