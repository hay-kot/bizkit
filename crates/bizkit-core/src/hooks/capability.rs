//! Host functions a module offers to scripts as `ctx.<name>`.
//!
//! A module registers one with `ModuleContext::script_capability`. The
//! scripts runner is the only consumer: it asks the platform which
//! capabilities a run gets and does not know which module provides them.

use std::fmt;
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use serde_json::Value;

use super::{HookPoint, HookTarget};
use crate::app::Platform;

/// One method of a capability, as the script API reference shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapabilityMethod {
    /// The name a script calls: `ctx.<capability>.<name>`. A lowercase
    /// letter first, then letters, digits and `_`.
    pub name: &'static str,
    /// How to call it, such as `await ctx.mail.send({ to, subject, text })`.
    pub signature: &'static str,
    /// What it does, with its limits, in one line.
    pub summary: &'static str,
}

/// What a capability knows about the run that calls it.
#[derive(Debug, Clone)]
pub struct CapabilityCall {
    /// The platform.
    pub platform: Platform,
    /// Whose script runs. `target.scope` is the script's workspace and
    /// project: act only inside it.
    pub target: HookTarget,
    /// The hook point the script runs on.
    pub point: HookPoint,
    /// When the run's time budget ends. The runner also stops waiting at
    /// this time, so work that outlasts it is lost.
    pub deadline: Instant,
}

/// A host function set. Scripts call each method as
/// `await ctx.<name>.<method>(arg)`. The argument and the result cross as
/// JSON, and the runner caps their size.
#[async_trait]
pub trait ScriptCapability: Send + Sync + fmt::Debug + 'static {
    /// The methods, at least one. Names are unique in the capability.
    fn methods(&self) -> &'static [CapabilityMethod];

    /// Whether scripts on `point` get the capability. The default is async
    /// points only: a sync point has a budget of milliseconds and a request
    /// waits on it.
    fn available_on(&self, point: &HookPoint) -> bool {
        !point.is_sync()
    }

    /// Runs `method`, which is one of [`methods`](Self::methods).
    ///
    /// # Errors
    ///
    /// The message a script sees as the text of its exception. It must hold
    /// no secret and no internal detail. The runner also removes the
    /// project's secret values from it.
    async fn call(&self, cx: &CapabilityCall, method: &str, arg: Value) -> Result<Value, String>;
}

/// A capability a run gets, with the name scripts use for it.
#[derive(Debug, Clone)]
pub struct ActiveCapability {
    /// The `ctx` member, such as `mail`.
    pub name: &'static str,
    /// The implementation.
    pub capability: Arc<dyn ScriptCapability>,
}

/// Names a capability can't take: `ctx` members of the runner, and
/// properties every object has.
pub(crate) const RESERVED_NAMES: [&str; 5] =
    ["log", "secrets", "fetch", "constructor", "prototype"];

/// A capability with the module that provides it.
#[derive(Debug, Clone)]
pub(crate) struct RegisteredCapability {
    pub(crate) name: &'static str,
    /// The module whose feature toggle hides the capability. `None` for
    /// core, which can't be turned off.
    pub(crate) provider: Option<&'static str>,
    pub(crate) capability: Arc<dyn ScriptCapability>,
}

impl Platform {
    /// The capabilities a script of the workspace gets on `point`, in
    /// registration order: those that are available on the point and whose
    /// module is on in the workspace.
    ///
    /// # Errors
    ///
    /// When a feature toggle can't be read.
    pub async fn script_capabilities(
        &self,
        point: &HookPoint,
        workspace_id: crate::ids::WorkspaceId,
    ) -> anyhow::Result<Vec<ActiveCapability>> {
        let mut active = Vec::new();
        for registered in &self.hooks().capabilities {
            if !registered.capability.available_on(point) {
                continue;
            }
            if let Some(module) = registered.provider
                && !self.access().feature_enabled(workspace_id, module).await?
            {
                continue;
            }
            active.push(ActiveCapability {
                name: registered.name,
                capability: Arc::clone(&registered.capability),
            });
        }
        Ok(active)
    }
}
