//! Scripts: their owners, names and sources.

use bizkit_core::id_type;
use bizkit_core::time::UnixMillis;
use bizkit_core::validate::FieldErrors;
use serde::Serialize;
use utoipa::ToSchema;

use crate::MAX_SOURCE_BYTES;

id_type!(ScriptId, "The ID of a script.");

/// A script as the API shows it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct Script {
    /// The script ID.
    pub id: ScriptId,
    /// The kind of item that owns the script, such as `forms.form`. Fixed
    /// after create.
    pub target_kind: String,
    /// The ID of the owning item. Fixed after create. The script is deleted
    /// with the item.
    pub target_id: String,
    /// The hook point it runs on, such as `forms.submission_created`. Fixed
    /// after create. An item has at most one script per hook point.
    pub hook: String,
    /// A display name.
    pub name: String,
    /// The JavaScript module. Its default export runs.
    pub source: String,
    /// Whether the script runs.
    pub enabled: bool,
    /// When it was created.
    pub created_at: UnixMillis,
    /// When it last changed.
    pub updated_at: UnixMillis,
}

/// A script in a list: everything but the source.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ScriptSummary {
    /// The script ID.
    pub id: ScriptId,
    /// The kind of item that owns the script, such as `forms.form`. Fixed
    /// after create.
    pub target_kind: String,
    /// The ID of the owning item. Fixed after create. The script is deleted
    /// with the item.
    pub target_id: String,
    /// The hook point it runs on.
    pub hook: String,
    /// A display name.
    pub name: String,
    /// Whether the script runs.
    pub enabled: bool,
    /// When it was created.
    pub created_at: UnixMillis,
    /// When it last changed.
    pub updated_at: UnixMillis,
}

impl From<Script> for ScriptSummary {
    fn from(script: Script) -> Self {
        Self {
            id: script.id,
            target_kind: script.target_kind,
            target_id: script.target_id,
            hook: script.hook,
            name: script.name,
            enabled: script.enabled,
            created_at: script.created_at,
            updated_at: script.updated_at,
        }
    }
}

/// Checks the source's size. Whether it loads is the sandbox's call.
pub(crate) fn check_source(errors: &mut FieldErrors, source: &str) {
    if source.trim().is_empty() {
        errors.add("source", "must not be empty");
    } else if source.len() > MAX_SOURCE_BYTES {
        errors.add("source", format!("must be at most {} KiB", MAX_SOURCE_BYTES >> 10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_are_checked_for_size() {
        let mut errors = FieldErrors::default();
        check_source(&mut errors, "export default () => 1");
        assert!(errors.is_empty());
        check_source(&mut errors, "  ");
        check_source(&mut errors, &"x".repeat(MAX_SOURCE_BYTES + 1));
        assert_eq!(errors.as_map()["source"].len(), 2);
    }
}
