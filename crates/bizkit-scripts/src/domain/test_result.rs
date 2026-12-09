//! What a test run reports, per case.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;

/// How a case ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CaseOutcome {
    /// The script ran and the result met every expectation.
    Pass,
    /// The script ran and the result missed an expectation. `reason` says
    /// which.
    Fail,
    /// The script did not produce a result: it threw, ran out of time or
    /// memory, returned a value the hook point refuses, or the case did not
    /// run. `error` says why.
    Error,
}

/// A `ctx.fetch` call of a case. It was recorded and answered by the case's
/// canned reply, never sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub(crate) struct FetchCall {
    /// The HTTP method.
    pub method: String,
    /// The full URL.
    pub url: String,
    /// The request headers. Secrets show as `<NAME>`.
    pub headers: BTreeMap<String, String>,
    /// The request body, cut at 8 KiB.
    pub body: String,
}

/// The result of one case.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct CaseResult {
    /// The case name.
    pub name: String,
    /// How it ended.
    pub outcome: CaseOutcome,
    /// What the script returned. Absent when it returned nothing or failed.
    #[schema(value_type = Option<Value>)]
    pub output: Option<Value>,
    /// What the script logged.
    pub logs: Vec<String>,
    /// The `ctx.fetch` calls, in order.
    pub fetch_calls: Vec<FetchCall>,
    /// Why the run failed. Set on `error`.
    pub error: Option<String>,
    /// Which expectation the result missed. Set on `fail`.
    pub reason: Option<String>,
    /// How long the run took, in milliseconds.
    pub duration_ms: u64,
}

impl CaseResult {
    /// A case that did not run.
    pub(crate) fn skipped(name: &str, why: &str) -> Self {
        Self {
            name: name.to_owned(),
            outcome: CaseOutcome::Error,
            output: None,
            logs: Vec::new(),
            fetch_calls: Vec::new(),
            error: Some(why.to_owned()),
            reason: None,
            duration_ms: 0,
        }
    }
}
