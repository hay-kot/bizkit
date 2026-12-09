//! A recorded run of a script.

use bizkit_core::hooks::RunStatus;
use bizkit_core::id_type;
use bizkit_core::time::UnixMillis;
use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;

use super::ScriptId;

id_type!(RunId, "The ID of a recorded script run.");

/// How many runs a script keeps. The oldest go when a newer one is recorded.
pub(crate) const KEEP_RUNS: i64 = 100;

/// What started a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ScriptRunCause {
    /// A request waited for it, on a sync hook point.
    Sync,
    /// An event on an async hook point queued it.
    Event,
    /// Someone ran it by hand.
    Test,
}

impl ScriptRunCause {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Sync => "sync",
            Self::Event => "event",
            Self::Test => "test",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        [Self::Sync, Self::Event, Self::Test].into_iter().find(|cause| cause.as_str() == text)
    }
}

/// A run to record. The text fields are already redacted.
#[derive(Debug, Clone)]
pub(crate) struct NewRun {
    pub script_id: ScriptId,
    pub cause: ScriptRunCause,
    pub status: RunStatus,
    pub attempt: Option<u32>,
    pub duration_ms: i64,
    pub error: Option<String>,
    pub logs: Vec<String>,
    pub output: Option<Value>,
}

/// A run in a list: how it went, without its logs and output.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ScriptRunSummary {
    /// The run ID.
    pub id: RunId,
    /// The script.
    pub script_id: ScriptId,
    /// What started it.
    pub cause: ScriptRunCause,
    /// How it ended.
    pub status: RunStatus,
    /// Which attempt of the job this was, for runs caused by an event.
    pub attempt: Option<u32>,
    /// How long it took, in milliseconds.
    pub duration_ms: i64,
    /// Why it failed, with secrets replaced by `[secret:NAME]`.
    pub error: Option<String>,
    /// When it was recorded.
    pub created_at: UnixMillis,
}

/// One run with everything it recorded. Secret values in the error, the
/// logs and the output are replaced by `[secret:NAME]`.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ScriptRun {
    /// The run ID.
    pub id: RunId,
    /// The script.
    pub script_id: ScriptId,
    /// What started it.
    pub cause: ScriptRunCause,
    /// How it ended.
    pub status: RunStatus,
    /// Which attempt of the job this was, for runs caused by an event.
    pub attempt: Option<u32>,
    /// How long it took, in milliseconds.
    pub duration_ms: i64,
    /// Why it failed.
    pub error: Option<String>,
    /// What the script logged, at most 50 lines.
    pub logs: Vec<String>,
    /// The value the script returned. Absent when it returned nothing or
    /// failed.
    #[schema(value_type = Option<Value>)]
    pub output: Option<Value>,
    /// When it was recorded.
    pub created_at: UnixMillis,
}

impl From<ScriptRun> for ScriptRunSummary {
    fn from(run: ScriptRun) -> Self {
        Self {
            id: run.id,
            script_id: run.script_id,
            cause: run.cause,
            status: run.status,
            attempt: run.attempt,
            duration_ms: run.duration_ms,
            error: run.error,
            created_at: run.created_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn causes_round_trip_through_their_names() {
        for cause in [ScriptRunCause::Sync, ScriptRunCause::Event, ScriptRunCause::Test] {
            assert_eq!(ScriptRunCause::parse(cause.as_str()), Some(cause));
        }
        assert_eq!(ScriptRunCause::parse("other"), None);
    }
}
