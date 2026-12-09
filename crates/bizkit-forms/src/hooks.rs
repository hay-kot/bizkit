//! What scripts can attach to: forms as a target kind, the sync
//! `forms.pre_validate` point and the async `forms.submission_created`
//! point.

use std::collections::BTreeMap;
use std::time::Duration;

use async_trait::async_trait;
use bizkit_core::Platform;
use bizkit_core::db::WorkspaceScope;
use bizkit_core::hooks::{
    Caps, HookDocs, HookField, HookKind, HookPoint, HookSource, HookTarget, OnFailure,
    TargetEntity, TargetKind, TargetResolver,
};
use bizkit_core::ids::ProjectId;
use bizkit_core::jobs::Event;
use serde_json::{Value, json};

use crate::domain::verdict;
use crate::domain::{FormId, StoredForm, is_control};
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

/// Runs in the submit request after the bot checks pass, before field
/// validation.
pub(crate) const PRE_VALIDATE: HookPoint = HookPoint {
    id: "forms.pre_validate",
    summary: "Before field validation, for submissions that passed the bot checks. Return nothing or {action: 'accept'}, {action: 'reject', errors: {field: ['message']}}, or {action: 'spam', reason}.",
    sample: pre_validate_sample,
    kind: HookKind::Sync { budget: Duration::from_millis(50), output: verdict::check },
    target: Some(&FORM),
    caps: Caps { secrets: false, fetch: false },
    on_failure: OnFailure::Open,
    redact_input: &[],
    docs: HookDocs {
        input: &[
            HookField::new("form.id", "The form's ID."),
            HookField::new("form.name", "The form's name."),
            HookField::new("form.project_id", "The project that owns the form."),
            HookField::new(
                "fields",
                "The submitted values by field name, each a list of strings. Control fields such as the honeypot are left out.",
            ),
        ],
        output: &[
            HookField::new("undefined or null", "Accept the submission unchanged."),
            HookField::new("{ action: 'accept' }", "Accept the submission."),
            HookField::new(
                "{ action: 'reject', errors: { field: ['message'] } }",
                "Refuse it with field errors. The sender sees them.",
            ),
            HookField::new(
                "{ action: 'spam', reason }",
                "Store it as spam. The reason is optional.",
            ),
        ],
    },
};

fn pre_validate_sample() -> Value {
    json!({
        "form": {
            "id": "0190a5d0-0000-7000-8000-000000000001",
            "name": "Contact",
            "project_id": "0190a5d0-0000-7000-8000-000000000003",
        },
        "fields": { "email": ["ada@example.com"], "message": ["Hello there"] },
    })
}

/// The `forms.pre_validate` input: the form and the submitted values by
/// field name, without control fields.
pub(crate) fn pre_validate_input(
    form: &StoredForm,
    project_id: ProjectId,
    raw: &BTreeMap<String, Vec<String>>,
) -> Value {
    let fields: BTreeMap<&str, &Vec<String>> = raw
        .iter()
        .filter(|(name, _)| !is_control(name))
        .map(|(name, values)| (name.as_str(), values))
        .collect();
    json!({
        "form": { "id": form.id, "name": form.name, "project_id": project_id },
        "fields": fields,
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
    redact_input: &[],
    docs: HookDocs {
        input: &[
            HookField::new("form.id", "The form's ID."),
            HookField::new("form.name", "The form's name."),
            HookField::new("submission.id", "The submission's ID."),
            HookField::new("submission.created_at", "When it arrived, in Unix milliseconds."),
            HookField::new("submission.data", "The stored values by field name."),
        ],
        output: &[],
    },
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
            .map(|(form, project_id)| TargetEntity { id: form.id.to_string(), project_id })
            .collect())
    }
}

/// Turns a [`SubmissionCreated`] into the scripts' target and input.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SubmissionSource;

impl HookSource<SubmissionCreated> for SubmissionSource {
    fn target(&self, event: &SubmissionCreated) -> Option<HookTarget> {
        Some(HookTarget { scope: event.scope, entity: event.form_id.to_string() })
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
            store::get_submission(db.read(), &event.scope, event.form_id, event.submission_id)
                .await?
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

#[cfg(test)]
mod tests {
    use bizkit_core::time::UnixMillis;

    use super::*;
    use crate::domain::BotCheck;

    #[test]
    fn the_input_drops_control_fields() {
        let form = StoredForm {
            id: FormId::new(),
            public_key: "k".to_owned(),
            name: "Contact".to_owned(),
            enabled: true,
            redirect_url: None,
            fields: Vec::new(),
            bot_check: BotCheck::Honeypot,
            min_fill_ms: 0,
            challenge_key: None,
            created_at: UnixMillis(0),
            updated_at: UnixMillis(0),
        };
        let raw = BTreeMap::from([
            ("email".to_owned(), vec!["a@example.com".to_owned()]),
            ("_gotcha".to_owned(), vec![String::new()]),
            ("altcha".to_owned(), vec!["proof".to_owned()]),
        ]);
        let project_id = ProjectId::new();
        let input = pre_validate_input(&form, project_id, &raw);
        assert_eq!(input["fields"], json!({"email": ["a@example.com"]}), "control fields gone");
        assert_eq!(input["form"]["name"], "Contact", "form");
        assert_eq!(input["form"]["project_id"], json!(project_id), "project");
    }
}
