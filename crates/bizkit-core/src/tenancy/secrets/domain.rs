//! Secret names, values and what seals them to their row.

use std::fmt;

use serde::Serialize;
use utoipa::ToSchema;

use crate::db::ProjectScope;
use crate::time::UnixMillis;
use crate::validate::FieldErrors;

/// The longest secret value, in bytes.
pub(super) const MAX_VALUE_BYTES: usize = 4096;

/// The longest secret name.
const MAX_NAME_LEN: usize = 64;

/// An opened secret. `Debug` hides it, so it can't reach a log by accident.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(String);

impl SecretValue {
    pub(super) const fn new(value: String) -> Self {
        Self(value)
    }

    /// The value. Call it where the value is used and nowhere else.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretValue(..)")
    }
}

/// What the API shows of a secret: never the value.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct SecretInfo {
    /// The name, such as `STRIPE_KEY`.
    pub name: String,
    /// When it was first set.
    pub created_at: UnixMillis,
    /// When its value last changed.
    pub updated_at: UnixMillis,
}

/// True for `^[A-Z][A-Z0-9_]{0,63}$`.
pub(super) fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_uppercase())
        && name.len() <= MAX_NAME_LEN
        && bytes.all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

pub(super) fn check_name(errors: &mut FieldErrors, name: &str) {
    if !valid_name(name) {
        errors.add("name", "must be 1 to 64 characters of A-Z, 0-9 and _, starting with a letter");
    }
}

pub(super) fn check_value(errors: &mut FieldErrors, value: &str) {
    if value.is_empty() || value.len() > MAX_VALUE_BYTES {
        errors.add("value", format!("must be 1 to {MAX_VALUE_BYTES} bytes"));
    }
}

/// The associated data that ties a sealed value to its workspace, project
/// and name, so a copied row doesn't open.
pub(super) fn aad(scope: &ProjectScope, name: &str) -> Vec<u8> {
    format!("secret:{}:{}:{name}", scope.workspace_id(), scope.project_id()).into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{ProjectId, WorkspaceId};

    #[test]
    fn names_are_upper_snake_case() {
        for ok in ["A", "STRIPE_KEY", "A1_B2", &"A".repeat(64)] {
            assert!(valid_name(ok), "{ok}");
        }
        for bad in ["", "a", "1A", "_A", "A-B", "Aa", "A B", &"A".repeat(65)] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    #[test]
    fn aad_names_workspace_project_and_name() {
        let scope = ProjectScope::for_tests(WorkspaceId::new(), ProjectId::new());
        let text = String::from_utf8(aad(&scope, "KEY")).unwrap();
        assert_eq!(text, format!("secret:{}:{}:KEY", scope.workspace_id(), scope.project_id()));
    }

    #[test]
    fn debug_hides_the_value() {
        assert_eq!(format!("{:?}", SecretValue::new("hunter2".into())), "SecretValue(..)");
    }
}
