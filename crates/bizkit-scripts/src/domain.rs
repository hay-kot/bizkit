//! What scripts are, without storage or HTTP: owners, names, sources and
//! the shape of a recorded run.

mod run;
mod script;

pub use self::run::RunId;
pub(crate) use self::run::{KEEP_RUNS, NewRun, ScriptRun, ScriptRunCause, ScriptRunSummary};
pub use self::script::ScriptId;
pub(crate) use self::script::{Script, ScriptSummary, check_source};
