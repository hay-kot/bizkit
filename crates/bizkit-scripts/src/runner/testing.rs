//! Test runs: cases against a source, with no side effects.
//!
//! A run gets a sandbox of its own, so tests never take threads from the
//! pools that serve requests, and an HTTP client that records and answers
//! instead of sending. Secrets read as `<NAME>`, or as the test value a case
//! sets: the real values never enter the sandbox.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use bizkit_core::Platform;
use bizkit_core::db::ProjectScope;
use bizkit_core::hooks::{HookKind, HookPoint, RunStatus};
use tokio::time::Instant;

use super::stub_http::StubHttp;
use super::{ScriptsRunner, secrets};
use crate::domain::{CaseOutcome, CaseResult, Grade, TestCase};
use crate::{RunReport, RunRequest, Sandbox};

/// How long a test run can take in all. Async points allow 10 s a case, so
/// 20 slow cases would hold a request for minutes.
const RUN_DEADLINE: Duration = Duration::from_secs(30);

impl ScriptsRunner {
    /// Runs `cases` in order on `source`. A case that ends in an error does
    /// not stop the others.
    ///
    /// # Errors
    ///
    /// When the project's secret names can't be read.
    pub(crate) async fn run_cases(
        &self,
        platform: &Platform,
        scope: &ProjectScope,
        (point, source): (&HookPoint, &str),
        cases: &[TestCase],
    ) -> anyhow::Result<Vec<CaseResult>> {
        let placeholders = if point.caps.secrets {
            secrets::load(platform, scope).await?
        } else {
            secrets::Loaded::default()
        };
        let secret_values = placeholders
            .values
            .into_keys()
            .map(|name| {
                let placeholder = format!("<{name}>");
                (name, placeholder)
            })
            .collect::<BTreeMap<_, _>>();
        let http = Arc::new(StubHttp::new(platform.http().reach()));
        let sandbox = Sandbox::new(Arc::<StubHttp>::clone(&http));
        let source: Arc<str> = Arc::from(source);
        let started = Instant::now();
        let mut results = Vec::with_capacity(cases.len());
        for case in cases {
            if started.elapsed() > RUN_DEADLINE {
                let why = format!("skipped: the test run took over {} s", RUN_DEADLINE.as_secs());
                results.push(CaseResult::skipped(&case.name, &why));
                continue;
            }
            http.answer_with(case.reply());
            let request = RunRequest {
                source: Arc::clone(&source),
                input: case.input.clone(),
                secrets: point.caps.secrets.then(|| {
                    let mut values = secret_values.clone();
                    values.extend(case.secrets.clone());
                    values
                }),
                unreadable_secrets: placeholders.unreadable.clone(),
                fetch: point.caps.fetch,
                // Capabilities reach host functions with side effects, so a test
                // run has none: `ctx.<name>` is missing and a script that calls it errors.
                capabilities: None,
            };
            let report = match point.kind {
                HookKind::Sync { budget, output } => {
                    let mut report = sandbox.run_sync(request, budget).await;
                    if report.status == RunStatus::Ok
                        && let Err(message) =
                            output(report.output.as_ref().unwrap_or(&serde_json::Value::Null))
                    {
                        report.status = RunStatus::InvalidOutput;
                        report.error = Some(message);
                    }
                    report
                }
                HookKind::Async { .. } => sandbox.run_async(request).await,
            };
            results.push(result_of(case, report, http.take_calls()));
        }
        Ok(results)
    }
}

fn result_of(
    case: &TestCase,
    report: RunReport,
    fetch_calls: Vec<crate::domain::FetchCall>,
) -> CaseResult {
    let (outcome, error, reason) = if report.status == RunStatus::Ok {
        match case.grade(report.output.as_ref(), &report.logs) {
            Grade::Pass => (CaseOutcome::Pass, None, None),
            Grade::Fail(reason) => (CaseOutcome::Fail, None, Some(reason)),
        }
    } else {
        let error = report.error.unwrap_or_else(|| format!("the run ended {}", report.status));
        (CaseOutcome::Error, Some(error), None)
    };
    CaseResult {
        name: case.name.clone(),
        outcome,
        output: report.output,
        logs: report.logs,
        fetch_calls,
        error,
        reason,
        duration_ms: u64::try_from(report.duration.as_millis()).unwrap_or(u64::MAX),
    }
}
