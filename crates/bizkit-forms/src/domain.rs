//! What forms and their submissions are, without storage or HTTP.

mod form;
mod spam;
mod submission;

pub use self::form::FormId;
pub(crate) use self::form::{Form, StoredForm, clean_redirect_url, new_public_key};
pub(crate) use self::spam::decide;
pub use self::submission::SubmissionId;
pub(crate) use self::submission::{FieldValue, NewSubmission, Submission, SubmissionStatus};
