//! Input values that a run record must not keep.
//!
//! A run record stores a script's logs, output and error, never its input.
//! A script can still log what it was given, so on some points the values
//! of one input object are scrubbed from the record.

use std::collections::BTreeMap;

use serde_json::Value;

use super::record::PendingRun;
use crate::redact::Redactor;

/// The points whose input holds values that can carry tokens, with the JSON
/// pointer to the object of them. `feeds.verify` gets the raw request
/// headers, which keep `Authorization` and signatures. The record keeps the
/// header names only: a value shows as `[header:NAME]`.
const POINTS: &[(&str, &str)] = &[("feeds.verify", "/request/headers")];

/// The redactor for a call of `point_id` with `input`, if the point has
/// sensitive values.
pub(super) fn redactor(point_id: &str, input: &Value) -> Option<Redactor> {
    let (_, pointer) = POINTS.iter().find(|(id, _)| *id == point_id)?;
    let values: BTreeMap<String, String> = input
        .pointer(pointer)?
        .as_object()?
        .iter()
        .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
        .collect();
    Some(Redactor::labelled("header", &values))
}

/// Scrubs a run record in place.
pub(super) fn scrub(redactor: &Redactor, pending: &mut PendingRun) {
    let run = &mut pending.run;
    run.error = run.error.take().map(|error| redactor.text(&error));
    run.logs = run.logs.iter().map(|line| redactor.text(line)).collect();
    run.output = run.output.take().map(|output| redactor.json(output));
}
