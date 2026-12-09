//! Input values that a run record must not keep.
//!
//! A run record stores a script's logs, output and error, never its input.
//! A script can still log what it was given, so on some points the values
//! of the input objects a point names are scrubbed from the record.

use std::collections::BTreeMap;

use bizkit_core::hooks::HookPoint;
use serde_json::Value;

use super::record::PendingRun;
use crate::redact::Redactor;

/// The redactor for a call of `point` with `input`, if the point declares
/// sensitive input. The record keeps the names of the values only: a value
/// shows as `[header:NAME]`.
pub(super) fn redactor(point: &HookPoint, input: &Value) -> Option<Redactor> {
    let values: BTreeMap<String, String> = point
        .redact_input
        .iter()
        .filter_map(|pointer| input.pointer(pointer)?.as_object())
        .flatten()
        .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
        .collect();
    (!values.is_empty()).then(|| Redactor::labelled("header", &values))
}

/// Scrubs a run record in place.
pub(super) fn scrub(redactor: &Redactor, pending: &mut PendingRun) {
    let run = &mut pending.run;
    run.error = run.error.take().map(|error| redactor.text(&error));
    run.logs = run.logs.iter().map(|line| redactor.text(line)).collect();
    run.output = run.output.take().map(|output| redactor.json(output));
}
