//! What forms and their submissions are, without storage or HTTP.

pub(crate) mod altcha;
mod contact;
pub(crate) mod export;
mod fields;
mod form;
mod spam;
mod submission;
pub(crate) mod verdict;

pub(crate) use self::contact::find_contact;
pub(crate) use self::fields::{FieldDef, FieldKind, check_defs, is_control};
pub use self::form::FormId;
pub(crate) use self::form::{
    BotCheck, DEFAULT_MIN_FILL_MS, Form, FormStats, MAX_MIN_FILL_MS, StoredForm,
    clean_redirect_url, new_challenge_key, new_public_key,
};
pub(crate) use self::spam::{Decision, decide, screen};
pub use self::submission::SubmissionId;
pub(crate) use self::submission::{
    FieldValue, NewSubmission, StatusFilter, Submission, SubmissionCounts, SubmissionStatus,
};
