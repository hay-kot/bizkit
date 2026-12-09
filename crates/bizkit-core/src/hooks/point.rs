//! Hook point declarations: where a module lets scripts run.

use std::time::Duration;

use serde_json::Value;

use super::TargetKind;

/// The longest budget a sync point may declare.
pub const MAX_SYNC_BUDGET: Duration = Duration::from_millis(100);

/// How long past a sync point's budget core waits for the runner. The runner
/// answers by its own deadline; this only covers a runner stuck on something
/// else, so it can't hold up the request.
pub const SYNC_GRACE: Duration = Duration::from_secs(1);

/// What a script on a point may use besides `ctx.log`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Caps {
    /// `ctx.secrets`.
    pub secrets: bool,
    /// `ctx.fetch`. Sync points can't declare it.
    pub fetch: bool,
}

/// What a failed sync run means for the caller. Async points always fail by
/// retry, so they ignore it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnFailure {
    /// Go on as if no script ran.
    Open,
    /// Hand the failure to the caller, which refuses the request.
    Closed,
}

/// When a hook point runs.
#[derive(Debug, Clone, Copy)]
pub enum HookKind {
    /// Runs in the request. One script runs per call.
    Sync {
        /// The script's time budget, above zero and at most [`MAX_SYNC_BUDGET`].
        budget: Duration,
        /// Checks the shape of a returned value. A failure counts as
        /// [`RunStatus::InvalidOutput`](super::RunStatus::InvalidOutput).
        output: fn(&Value) -> Result<(), String>,
    },
    /// Runs as a job for each event named `event`. Every matching script
    /// runs, and a failed run retries with the job's attempts.
    Async {
        /// The event name, `Event::NAME`.
        event: &'static str,
    },
}

/// One entry of a point's input or output contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HookField {
    /// The field path, such as `form.id`, or for an output the shape, such
    /// as `{ action: 'reject', errors }`.
    pub name: &'static str,
    /// What it holds or means, in one line.
    pub doc: &'static str,
}

impl HookField {
    /// A field with its description.
    #[must_use]
    pub const fn new(name: &'static str, doc: &'static str) -> Self {
        Self { name, doc }
    }
}

/// What a point passes to a script and what it reads back, for the script
/// editor's API reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HookDocs {
    /// The fields of the script's first argument.
    pub input: &'static [HookField],
    /// The values the point accepts as a return value. Empty when the
    /// point ignores it.
    pub output: &'static [HookField],
}

impl HookDocs {
    /// No documented contract.
    pub const NONE: Self = Self { input: &[], output: &[] };
}

/// A place a module lets scripts run. IDs start with the owning module:
/// `<module>.<name>`, such as `forms.pre_validate`.
#[derive(Debug, Clone, Copy)]
pub struct HookPoint {
    /// The point ID.
    pub id: &'static str,
    /// One line for the editor and the hooks list.
    pub summary: &'static str,
    /// A sample input, for test runs and the editor.
    pub sample: fn() -> Value,
    /// When the point runs.
    pub kind: HookKind,
    /// The kind of entity that owns scripts on this point. Registration
    /// fails without it.
    pub target: Option<&'static TargetKind>,
    /// What scripts on this point may use.
    pub caps: Caps,
    /// What a failed sync run means. Ignored for async points.
    pub on_failure: OnFailure,
    /// JSON pointers into the input, each to an object whose string values
    /// can carry tokens, such as raw request headers. The runner scrubs
    /// those values from the logs, output and error of a stored run, and
    /// keeps the names. A pointer that finds no object is ignored.
    pub redact_input: &'static [&'static str],
    /// The input and output contract, shown in the editor.
    pub docs: HookDocs,
}

impl HookPoint {
    /// Whether the point runs inside the request.
    #[must_use]
    pub const fn is_sync(&self) -> bool {
        matches!(self.kind, HookKind::Sync { .. })
    }
}
