//! The decision on a raw submission: inbox or spam, and the fields to keep.

use std::collections::BTreeMap;

use super::{FieldValue, SubmissionStatus};

/// The hidden field real visitors leave empty and bots fill.
const HONEYPOT: &str = "_gotcha";

/// What the checks decided before anything is written.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Decision {
    pub status: SubmissionStatus,
    pub spam_reason: Option<String>,
    pub data: BTreeMap<String, FieldValue>,
}

/// Fields the platform reads instead of the submitter: names starting with
/// `_`, such as the honeypot.
fn is_control(name: &str) -> bool {
    name.starts_with('_')
}

fn non_blank(values: Vec<String>) -> Vec<String> {
    values.into_iter().map(|value| value.trim().to_owned()).filter(|v| !v.is_empty()).collect()
}

/// Keeps every non-control field with a value, one value as text and
/// several as a list.
fn keep_all(raw: BTreeMap<String, Vec<String>>) -> BTreeMap<String, FieldValue> {
    raw.into_iter()
        .filter(|(name, _)| !is_control(name))
        .filter_map(|(name, values)| {
            let mut values = non_blank(values);
            match values.len() {
                0 => None,
                1 => values.pop().map(|value| (name, FieldValue::One(value))),
                _ => Some((name, FieldValue::Many(values))),
            }
        })
        .collect()
}

/// Decides one submission. A filled honeypot is spam.
pub(crate) fn decide(raw: BTreeMap<String, Vec<String>>) -> Decision {
    let caught = raw.get(HONEYPOT).is_some_and(|values| values.iter().any(|v| !v.is_empty()));
    let (status, spam_reason) = if caught {
        (SubmissionStatus::Spam, Some("honeypot".to_owned()))
    } else {
        (SubmissionStatus::Inbox, None)
    };
    Decision { status, spam_reason, data: keep_all(raw) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(pairs: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
        pairs
            .iter()
            .map(|(name, values)| {
                ((*name).to_owned(), values.iter().map(|v| (*v).to_owned()).collect())
            })
            .collect()
    }

    #[test]
    fn every_field_is_kept_and_control_fields_are_dropped() {
        let decision = decide(raw(&[
            ("name", &[" Ada "]),
            ("topics", &["a", "b"]),
            ("blank", &["  "]),
            ("_gotcha", &[""]),
            ("_next", &["x"]),
        ]));
        assert_eq!(decision.status, SubmissionStatus::Inbox, "no honeypot hit");
        assert_eq!(
            decision.data,
            BTreeMap::from([
                ("name".to_owned(), FieldValue::One("Ada".to_owned())),
                ("topics".to_owned(), FieldValue::Many(vec!["a".to_owned(), "b".to_owned()])),
            ]),
            "kept fields"
        );
    }

    #[test]
    fn a_filled_honeypot_is_spam_with_the_fields_kept() {
        let decision = decide(raw(&[("name", &["Bot"]), ("_gotcha", &["gotcha"])]));
        assert_eq!(decision.status, SubmissionStatus::Spam, "status");
        assert_eq!(decision.spam_reason.as_deref(), Some("honeypot"), "reason");
        assert!(decision.data.contains_key("name") && !decision.data.contains_key("_gotcha"));
    }
}
