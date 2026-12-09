//! `ctx.<name>.<method>`: carries a call from a sandbox thread to the main
//! tokio runtime, where the capability's module runs it. It follows
//! `ctx.fetch`: the sandbox thread blocks until the call answers or the
//! run's deadline passes.

use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use bizkit_core::Platform;
use bizkit_core::hooks::{ActiveCapability, CapabilityCall, HookPoint, HookTarget};
use futures::FutureExt as _;
use serde_json::{Value, json};

use super::capped;

/// The most capability calls one run can make, over all capabilities.
pub const MAX_CAPABILITY_CALLS: u32 = 10;
/// The longest one capability call can take.
pub const CAPABILITY_TIMEOUT: Duration = Duration::from_secs(5);
/// The largest serialized argument of a call.
pub const MAX_CAPABILITY_ARG_BYTES: usize = 64 << 10;
/// The largest serialized result of a call.
pub const MAX_CAPABILITY_RESULT_BYTES: usize = 64 << 10;
/// The longest error message a script sees from a capability, in characters.
const MAX_MESSAGE_CHARS: usize = 500;

/// The capabilities one run gets, and who the run is for.
#[derive(Debug, Clone)]
pub struct CapabilityGrant {
    /// The platform the capabilities act through.
    pub platform: Platform,
    /// Whose script runs.
    pub target: HookTarget,
    /// The point it runs on.
    pub point: HookPoint,
    /// What the script gets as `ctx.<name>`.
    pub capabilities: Vec<ActiveCapability>,
}

/// A grant with the runtime the calls run on. It holds no per-run state:
/// the sandbox thread turns it into a [`CapabilityBridge`] when the run
/// starts.
#[derive(Debug, Clone)]
pub(super) struct CapabilityEndpoint {
    grant: CapabilityGrant,
    handle: tokio::runtime::Handle,
}

impl CapabilityEndpoint {
    pub(super) const fn new(grant: CapabilityGrant, handle: tokio::runtime::Handle) -> Self {
        Self { grant, handle }
    }

    /// The bridge for one run whose calls all end by `deadline`.
    pub(super) fn start(&self, deadline: Instant) -> CapabilityBridge {
        CapabilityBridge { endpoint: self.clone(), deadline, calls: AtomicU32::new(0) }
    }
}

/// Runs one run's capability calls. The call count and the deadline are per
/// run.
#[derive(Debug)]
pub(super) struct CapabilityBridge {
    endpoint: CapabilityEndpoint,
    deadline: Instant,
    calls: AtomicU32,
}

impl CapabilityBridge {
    /// The capabilities and their methods, as JSON for the prelude:
    /// `{ "<name>": ["<method>", ...] }`.
    pub(super) fn describe(&self) -> String {
        let all: serde_json::Map<String, Value> = self
            .endpoint
            .grant
            .capabilities
            .iter()
            .map(|active| {
                let methods: Vec<&str> =
                    active.capability.methods().iter().map(|method| method.name).collect();
                (active.name.to_owned(), json!(methods))
            })
            .collect();
        Value::Object(all).to_string()
    }

    /// Runs one call and answers with JSON for the prelude: `{value}` or
    /// `{error}`.
    pub(super) fn call(&self, name: &str, method: &str, arg: &str) -> String {
        match self.run(name, method, arg) {
            Ok(value) => json!({ "value": value }).to_string(),
            Err(error) => json!({ "error": capped(&error, MAX_MESSAGE_CHARS) }).to_string(),
        }
    }

    fn run(&self, name: &str, method: &str, arg: &str) -> Result<Value, String> {
        let label = format!("ctx.{name}.{method}");
        if self.calls.fetch_add(1, Ordering::SeqCst) >= MAX_CAPABILITY_CALLS {
            return Err(format!("a run can make at most {MAX_CAPABILITY_CALLS} capability calls"));
        }
        let grant = &self.endpoint.grant;
        let capability = grant
            .capabilities
            .iter()
            .find(|active| active.name == name)
            .map(|active| &active.capability)
            .filter(|capability| capability.methods().iter().any(|m| m.name == method))
            .ok_or_else(|| format!("{label} does not exist"))?;
        if arg.len() > MAX_CAPABILITY_ARG_BYTES {
            return Err(format!(
                "{label}: the argument is over {} KiB",
                MAX_CAPABILITY_ARG_BYTES >> 10
            ));
        }
        let arg: Value =
            serde_json::from_str(arg).map_err(|err| format!("{label}: the argument: {err}"))?;
        let left = self.deadline.saturating_duration_since(Instant::now()).min(CAPABILITY_TIMEOUT);
        if left.is_zero() {
            return Err(format!("{label}: no time left in the run's budget"));
        }
        let cx = CapabilityCall {
            platform: grant.platform.clone(),
            target: grant.target.clone(),
            point: grant.point,
            deadline: self.deadline,
        };
        let capability = std::sync::Arc::clone(capability);
        let method = method.to_owned();
        // Built inside the block: a tokio timer made off the runtime panics.
        // The call also catches a capability's panic, which would abort
        // here because it can't unwind through QuickJS.
        let answered = self.endpoint.handle.block_on(async move {
            let call = AssertUnwindSafe(capability.call(&cx, &method, arg)).catch_unwind();
            tokio::time::timeout(left, call).await
        });
        let value = match answered {
            Err(_) => return Err(format!("{label}: timed out after {left:?}")),
            Ok(Err(_)) => return Err(format!("{label}: the capability failed")),
            Ok(Ok(Err(message))) => return Err(format!("{label}: {message}")),
            Ok(Ok(Ok(value))) => value,
        };
        let size = serde_json::to_vec(&value).map_or(usize::MAX, |bytes| bytes.len());
        if size > MAX_CAPABILITY_RESULT_BYTES {
            return Err(format!(
                "{label}: the result is over {} KiB",
                MAX_CAPABILITY_RESULT_BYTES >> 10
            ));
        }
        Ok(value)
    }
}
