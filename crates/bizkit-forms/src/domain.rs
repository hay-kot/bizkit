//! What forms and their submissions are, without storage or HTTP.

pub(crate) mod altcha;
mod fields;
mod form;
mod spam;
mod submission;
pub(crate) mod verdict;

pub(crate) use self::fields::{FieldDef, check_defs, is_control};
pub use self::form::FormId;
pub(crate) use self::form::{
    BotCheck, DEFAULT_MIN_FILL_MS, Form, MAX_MIN_FILL_MS, StoredForm, clean_redirect_url,
    new_challenge_key, new_public_key,
};
pub(crate) use self::spam::{Decision, decide, screen};
pub use self::submission::SubmissionId;
pub(crate) use self::submission::{FieldValue, NewSubmission, Submission, SubmissionStatus};
