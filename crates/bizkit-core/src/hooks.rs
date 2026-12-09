//! Hook points: places where a module lets workspace scripts run.
//!
//! A module declares its points in `Module::register` with
//! `ModuleContext::sync_hook` and `ModuleContext::async_hook`. One module
//! (scripts) provides the [`HookRunner`] with `ModuleContext::hook_runner`.
//! Without one, [`NoHooks`] makes every point inert.
//!
//! - A **sync** point runs inside a request through
//!   [`Platform::call_sync_hook`]. Its `on_failure` says whether a failed run
//!   continues the request or rejects it.
//! - An **async** point runs for each event. Core's fan-out runs inside
//!   `Bus::publish` and calls [`HookRunner::enqueue`] in the publisher's
//!   transaction, so each matching script gets one job, written with the
//!   change that caused the event. A failed job retries.
//!
//! A module can also offer host functions to scripts as `ctx.<name>`: see
//! [`ScriptCapability`].
//!
//! [`Platform::call_sync_hook`]: crate::Platform::call_sync_hook

mod capability;
mod fan_out;
mod platform;
mod point;
mod registry;
mod runner;
mod source;
mod status;
mod target;
#[cfg(feature = "test-hooks")]
pub(crate) mod test_point;

pub use self::capability::{ActiveCapability, CapabilityCall, CapabilityMethod, ScriptCapability};
pub(crate) use self::capability::{RESERVED_NAMES, RegisteredCapability};
pub(crate) use self::fan_out::HookFanOut;
pub use self::platform::HookResult;
pub use self::point::{
    Caps, HookDocs, HookField, HookKind, HookPoint, MAX_SYNC_BUDGET, OnFailure, SYNC_GRACE,
};
pub(crate) use self::registry::{HookRegistry, Hooks};
pub use self::runner::{HookRunner, NoHooks, SyncOutcome};
pub use self::source::HookSource;
pub use self::status::RunStatus;
pub use self::target::{HookTarget, TargetCleanup, TargetEntity, TargetKind, TargetResolver};
#[cfg(feature = "test-hooks")]
pub use self::test_point::TestEventFired;

#[cfg(test)]
mod tests;
