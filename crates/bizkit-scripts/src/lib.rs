//! The bizkit scripts module: user scripts that run on hook points other
//! modules declare, in a QuickJS sandbox. It stores scripts and their runs,
//! exposes them as operations and provides core's hook runner.

mod domain;
mod module;
mod ops;
mod redact;
mod reference;
mod runner;
mod sandbox;
#[cfg(feature = "test-hooks")]
mod seed;
mod store;

pub use crate::domain::{RunId, ScriptId};
pub use crate::module::ScriptsModule;
pub use crate::sandbox::{
    ASYNC_BUDGET, ASYNC_HARD, CAPABILITY_TIMEOUT, CapabilityGrant, FETCH_TIMEOUT,
    MAX_ASYNC_INPUT_BYTES, MAX_CAPABILITY_ARG_BYTES, MAX_CAPABILITY_CALLS,
    MAX_CAPABILITY_RESULT_BYTES, MAX_ERROR_CHARS, MAX_FETCHES, MAX_LOG_CHARS, MAX_LOG_LINES,
    MAX_OUTPUT_BYTES, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, MAX_SOURCE_BYTES, MAX_SYNC_BUDGET,
    MAX_SYNC_INPUT_BYTES, PoolLimits, RunReport, RunRequest, RunStatus, Sandbox, SandboxConfig,
};
