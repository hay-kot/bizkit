//! What scripts can attach to: forms as a target kind, and the
//! `forms.submission_created` point.

use async_trait::async_trait;
use bizkit_core::Platform;
use bizkit_core::db::{ProjectScope, WorkspaceScope};
use bizkit_core::hooks::{
    Caps, HookKind, HookPoint, HookSource, HookTarget, OnFailure, TargetEntity, TargetKind,
    TargetResolver,
};
use bizkit_core::jobs::Event;
use serde_json::{Value, json};

use crate::domain::FormId;
use crate::events::SubmissionCreated;
use crate::store;

/// Scripts on the forms points can bind to one form.
pub(crate) static FORM: TargetKind = TargetKind { id: "forms.form", noun: "form", plural: "forms" };

fn sample() -> Value {
    json!({
        "form": { "id": "0190a5d0-0000-7000-8000-000000000001", "name": "Contact" },
        "submission": {
            "id": "0190a5d0-0000-7000-8000-000000000002",
            "created_at": 1_796_688_000_000_u64,
            "data": { "name": "Ada", "email": "ada@example.com", "message": "Hello" },
        },
    })
}

/// Runs as a job after each inbox submission is stored.
pub(crate) const SUBMISSION_CREATED: HookPoint = HookPoint {
    id: "forms.submission_created",
    summary: "After each inbox submission is stored, such as to post it to a chat channel.",
    sample,
    kind: HookKind::Async { event: SubmissionCreated::NAME },
    target: Some(&FORM),
    caps: Caps { secrets: true, fetch: true },
    on_failure: OnFailure::Open,
};

/// Finds forms for the target picker and for binding checks.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FormResolver;

#[async_trait]
impl TargetResolver for FormResolver {
    async fn find(
        &self,
        platform: &Platform,
        scope: &WorkspaceScope,
        ids: &[String],
    ) -> anyhow::Result<Vec<TargetEntity>> {
        let ids: Vec<FormId> = ids.iter().filter_map(|id| id.parse().ok()).collect();
        let found = store::find_forms(platform.db(), scope, &ids).await?;
        Ok(found
            .into_iter()
            .map(|(form, project_id)| TargetEntity {
                id: form.id.to_string(),
                project_id,
                label: form.name,
            })
            .collect())
    }

    async fn list(
        &self,
        platform: &Platform,
        scope: &ProjectScope,
    ) -> anyhow::Result<Vec<TargetEntity>> {
        let forms = store::list_forms(platform.db(), scope).await?;
        Ok(forms
            .into_iter()
            .map(|form| TargetEntity {
                id: form.id.to_string(),
                project_id: scope.project_id(),
                label: form.name,
            })
            .collect())
    }
}

/// Turns a [`SubmissionCreated`] into the scripts' target and input.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SubmissionSource;

impl HookSource<SubmissionCreated> for SubmissionSource {
    fn target(&self, event: &SubmissionCreated) -> Option<HookTarget> {
        Some(HookTarget { scope: event.scope, entity: Some(event.form_id.to_string()) })
    }

    async fn input(
        &self,
        platform: &Platform,
        event: &SubmissionCreated,
    ) -> anyhow::Result<Option<Value>> {
        let db = platform.db();
        let Some(form) = store::get_form(db, &event.scope, event.form_id).await? else {
            return Ok(None);
        };
        let Some(submission) =
            store::get_submission(db, &event.scope, event.form_id, event.submission_id).await?
        else {
            return Ok(None);
        };
        Ok(Some(json!({
            "form": { "id": form.id, "name": form.name },
            "submission": {
                "id": submission.id,
                "created_at": submission.created_at,
                "data": submission.data,
            },
        })))
    }
}
