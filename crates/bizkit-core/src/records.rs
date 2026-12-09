//! Records that modules capture from the outside world, announced so other
//! modules can store or read them without depending on each other.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db::ProjectScope;
use crate::jobs::Event;
use crate::time::UnixMillis;

/// The entity a record or a contact came from, named like a hook target
/// kind.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceRef {
    /// The entity kind, such as `forms.form`.
    pub kind: String,
    /// The entity's ID.
    pub id: String,
}

/// A record that a source stored, such as an inbox form submission.
///
/// Publishers send it in the transaction that stores or releases the record,
/// so a subscriber sees it if and only if the change committed. The same
/// `record_id` can arrive more than once, for example when a submission moves
/// out of spam, back in and out again. Subscribers that store records must
/// treat a repeat as the same record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordCaptured {
    /// The source's project.
    pub scope: ProjectScope,
    /// What captured the record.
    pub source: SourceRef,
    /// The record's ID, unique within the source.
    pub record_id: String,
    /// When the source received the record.
    pub at: UnixMillis,
    /// The record's content. The publisher left out anything that must not
    /// leave the source, such as client IP addresses.
    pub payload: Value,
}

impl Event for RecordCaptured {
    const NAME: &'static str = "records.captured";
}
