//! The bizkit forms module: a form is created, a plain HTML page posts to
//! its public endpoint, the submission is stored and scripts on
//! `forms.submission_created` run.

mod cleanup;
mod domain;
mod download;
mod events;
mod hooks;
mod module;
mod ops;
mod public;
#[cfg(feature = "test-hooks")]
mod seed;
mod store;

pub use crate::domain::{FormId, SubmissionId};
pub use crate::module::FormsModule;
