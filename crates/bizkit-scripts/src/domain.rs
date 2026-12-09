//! What scripts are, without storage or HTTP: names, sources, targets and
//! the shape of a recorded run.

mod run;
mod script;

pub use self::run::RunId;
pub(crate) use self::run::{KEEP_RUNS, NewRun, ScriptRun, ScriptRunCause, ScriptRunSummary};
pub use self::script::ScriptId;
pub(crate) use self::script::{ANY_ENTITY, Script, ScriptSummary, check_source, clean_targets};
