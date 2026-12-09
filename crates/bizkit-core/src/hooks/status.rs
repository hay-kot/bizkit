//! How a script run ended.

use std::fmt;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// How a script run ended. The names match the stored `script_runs.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    /// The script returned.
    Ok,
    /// The script threw, failed to load, or broke a limit.
    Error,
    /// The script ran past its budget or its hard deadline.
    Timeout,
    /// The script returned a value the hook point doesn't accept.
    InvalidOutput,
    /// The queue was full or too many threads were still overrunning.
    Busy,
}

impl RunStatus {
    /// The snake-case name, as stored and serialized.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Error => "error",
            Self::Timeout => "timeout",
            Self::InvalidOutput => "invalid_output",
            Self::Busy => "busy",
        }
    }
}

impl fmt::Display for RunStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_serde() {
        for status in [
            RunStatus::Ok,
            RunStatus::Error,
            RunStatus::Timeout,
            RunStatus::InvalidOutput,
            RunStatus::Busy,
        ] {
            assert_eq!(
                serde_json::to_value(status).unwrap(),
                serde_json::json!(status.as_str()),
                "{status:?}"
            );
        }
    }
}
