//! Email addresses that modules collect, announced so other modules can act
//! on them without depending on each other.

use serde::{Deserialize, Serialize};

use crate::db::ProjectScope;
use crate::jobs::Event;

/// The longest name a [`ContactCaptured`] carries, in characters.
pub const MAX_NAME: usize = 200;

/// An email address someone gave through their own action, such as a form
/// submission.
///
/// Publishers send it in the transaction that stores that action, so a
/// subscriber sees it if and only if the action committed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactCaptured {
    /// The project that collected the address.
    pub scope: ProjectScope,
    /// The address. The publisher checked that it looks like one.
    pub email: String,
    /// A display name, at most [`MAX_NAME`] characters.
    pub name: Option<String>,
    /// What collected the address.
    pub source: CaptureSource,
}

impl Event for ContactCaptured {
    const NAME: &'static str = "contacts.captured";
}

/// The entity that collected an address, named like a hook target kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureSource {
    /// The entity kind, such as `forms.form`.
    pub kind: String,
    /// The entity's ID.
    pub id: String,
}
