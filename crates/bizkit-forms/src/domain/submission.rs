//! Submissions: what someone sent through a form.

use std::collections::BTreeMap;

use bizkit_core::id_type;
use bizkit_core::time::UnixMillis;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::FormId;

id_type!(SubmissionId, "The ID of a submission.");

/// Where a submission sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SubmissionStatus {
    /// A real submission.
    Inbox,
    /// Flagged by a bot check. Kept for review, never published to hooks.
    Spam,
}

impl SubmissionStatus {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Inbox => "inbox",
            Self::Spam => "spam",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        [Self::Inbox, Self::Spam].into_iter().find(|status| status.as_str() == text)
    }
}

/// Which submissions a list or an export takes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StatusFilter {
    /// Real submissions only. The default, like the UI's Inbox tab.
    #[default]
    Inbox,
    /// Flagged submissions only.
    Spam,
    /// Both.
    All,
}

impl StatusFilter {
    /// The status to match, or `None` for every status.
    pub(crate) const fn status(self) -> Option<SubmissionStatus> {
        match self {
            Self::Inbox => Some(SubmissionStatus::Inbox),
            Self::Spam => Some(SubmissionStatus::Spam),
            Self::All => None,
        }
    }
}

/// How many submissions a form holds in each status.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ToSchema)]
pub(crate) struct SubmissionCounts {
    /// Submissions in the inbox.
    pub inbox: i64,
    /// Submissions marked or flagged as spam.
    pub spam: i64,
}

/// One field's submitted value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
pub(crate) enum FieldValue {
    /// A single value.
    One(String),
    /// Several values, such as checked boxes.
    Many(Vec<String>),
}

impl FieldValue {
    /// The values as a list, one for a single value.
    pub(crate) fn values(&self) -> &[String] {
        match self {
            Self::One(value) => std::slice::from_ref(value),
            Self::Many(values) => values,
        }
    }
}

/// What someone sent through a form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub(crate) struct Submission {
    /// The submission ID.
    pub id: SubmissionId,
    /// The form.
    pub form_id: FormId,
    /// Inbox or spam.
    pub status: SubmissionStatus,
    /// Why a bot check flagged it, for spam.
    pub spam_reason: Option<String>,
    /// The values by field name.
    pub data: BTreeMap<String, FieldValue>,
    /// The sender's `User-Agent`, at most 512 characters.
    pub user_agent: Option<String>,
    /// The page that sent it (`Referer`), at most 512 characters.
    pub referer: Option<String>,
    /// When it arrived.
    pub created_at: UnixMillis,
}

/// A submission to store.
#[derive(Debug)]
pub(crate) struct NewSubmission {
    pub status: SubmissionStatus,
    pub spam_reason: Option<String>,
    pub data: BTreeMap<String, FieldValue>,
    pub user_agent: Option<String>,
    pub referer: Option<String>,
}
