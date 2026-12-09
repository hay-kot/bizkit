//! The events forms publishes.

use bizkit_core::db::ProjectScope;
use bizkit_core::jobs::Event;
use bizkit_core::records::{RecordCaptured, SourceRef};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::domain::{FormId, Submission, SubmissionId};
use crate::hooks::FORM;

/// Published in the insert transaction of each inbox submission. Spam
/// publishes nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SubmissionCreated {
    /// The form's project.
    pub scope: ProjectScope,
    /// The form.
    pub form_id: FormId,
    /// The new submission.
    pub submission_id: SubmissionId,
}

impl Event for SubmissionCreated {
    const NAME: &'static str = "forms.submission_created";
}

/// The [`RecordCaptured`] for a submission that sits in the inbox.
///
/// The payload holds what the submissions API shows: the field values, the
/// sender's `User-Agent` and the referring page. It never holds an address
/// of the sender, because the form does not store one.
pub(crate) fn record_captured(scope: &ProjectScope, submission: &Submission) -> RecordCaptured {
    RecordCaptured {
        scope: *scope,
        source: SourceRef { kind: FORM.id.to_owned(), id: submission.form_id.to_string() },
        record_id: submission.id.to_string(),
        at: submission.created_at,
        payload: json!({
            "fields": submission.data,
            "user_agent": submission.user_agent,
            "referer": submission.referer,
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use bizkit_core::time::UnixMillis;

    use super::*;
    use crate::domain::{FieldValue, SubmissionStatus};

    #[test]
    fn the_payload_carries_fields_and_safe_metadata() {
        let scope = ProjectScope::for_tests(WorkspaceId::new(), ProjectId::new());
        let submission = Submission {
            id: SubmissionId::new(),
            form_id: FormId::new(),
            status: SubmissionStatus::Inbox,
            spam_reason: None,
            data: BTreeMap::from([
                ("name".to_owned(), FieldValue::One("Ada".to_owned())),
                ("tags".to_owned(), FieldValue::Many(vec!["a".to_owned(), "b".to_owned()])),
            ]),
            user_agent: Some("curl/8".to_owned()),
            referer: None,
            created_at: UnixMillis(1_796_688_000_000),
        };
        let event = record_captured(&scope, &submission);
        assert_eq!(event.source.kind, "forms.form");
        assert_eq!(event.source.id, submission.form_id.to_string());
        assert_eq!(event.record_id, submission.id.to_string());
        assert_eq!(event.at, submission.created_at);
        assert_eq!(
            event.payload,
            json!({
                "fields": { "name": "Ada", "tags": ["a", "b"] },
                "user_agent": "curl/8",
                "referer": null,
            })
        );
    }
}
