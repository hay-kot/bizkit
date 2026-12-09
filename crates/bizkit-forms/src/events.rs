//! The events forms publishes.

use bizkit_core::db::ProjectScope;
use bizkit_core::jobs::Event;
use serde::{Deserialize, Serialize};

use crate::domain::{FormId, SubmissionId};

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
