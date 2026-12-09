//! What a `forms.pre_validate` script decided.

use bizkit_core::validate::FieldErrors;
use serde_json::Value;

/// The longest spam reason or error message a script can set.
pub(crate) const MAX_SCRIPT_TEXT: usize = 200;
/// The most fields a script's reject verdict can name.
const MAX_SCRIPT_ERRORS: usize = 50;

/// What a pre-validate script decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Go on to field validation.
    Accept,
    /// Refuse with these field errors (422).
    Reject(FieldErrors),
    /// Store as spam with this reason.
    Spam(String),
}

fn capped(text: &str) -> String {
    text.chars().take(MAX_SCRIPT_TEXT).collect()
}

/// Decodes a pre-validate script's return value: nothing, or an object with
/// an `action` of `accept`, `reject` (with `errors: {field: [message]}`) or
/// `spam` (with an optional `reason`).
///
/// # Errors
///
/// Why the value has the wrong shape.
pub(crate) fn decode(value: &Value) -> Result<Verdict, String> {
    let Some(object) = value.as_object() else {
        return if value.is_null() {
            Ok(Verdict::Accept)
        } else {
            Err("return nothing or an object with an action".to_owned())
        };
    };
    match object.get("action").and_then(Value::as_str) {
        Some("accept") => Ok(Verdict::Accept),
        Some("spam") => {
            let reason = object.get("reason").and_then(Value::as_str).map_or("", str::trim);
            Ok(Verdict::Spam(if reason.is_empty() { "script".to_owned() } else { capped(reason) }))
        }
        Some("reject") => reject(object.get("errors")).map(Verdict::Reject),
        _ => Err("action must be accept, reject or spam".to_owned()),
    }
}

fn reject(errors: Option<&Value>) -> Result<FieldErrors, String> {
    let shape = || "reject needs errors: {field: ['message']}".to_owned();
    let map = errors.and_then(Value::as_object).ok_or_else(shape)?;
    if map.is_empty() || map.len() > MAX_SCRIPT_ERRORS {
        return Err(format!("reject needs 1 to {MAX_SCRIPT_ERRORS} fields in errors"));
    }
    let mut out = FieldErrors::default();
    for (field, messages) in map {
        let messages = messages.as_array().ok_or_else(shape)?;
        if messages.is_empty() {
            return Err(shape());
        }
        for message in messages {
            out.add(capped(field), capped(message.as_str().ok_or_else(shape)?));
        }
    }
    Ok(out)
}

/// The output check of the `forms.pre_validate` point.
pub(crate) fn check(value: &Value) -> Result<(), String> {
    decode(value).map(|_| ())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn errors(pairs: &[(&str, &str)]) -> FieldErrors {
        let mut errors = FieldErrors::default();
        for (field, message) in pairs {
            errors.add(*field, *message);
        }
        errors
    }

    #[test]
    fn verdicts_decode() {
        assert_eq!(decode(&Value::Null), Ok(Verdict::Accept), "nothing accepts");
        assert_eq!(decode(&json!({"action": "accept"})), Ok(Verdict::Accept), "accept");
        assert_eq!(
            decode(&json!({"action": "spam", "reason": " casino "})),
            Ok(Verdict::Spam("casino".to_owned())),
            "spam with a reason"
        );
        assert_eq!(
            decode(&json!({"action": "spam"})),
            Ok(Verdict::Spam("script".to_owned())),
            "spam without a reason"
        );
        assert_eq!(
            decode(&json!({"action": "reject", "errors": {"email": ["is blocked"]}})),
            Ok(Verdict::Reject(errors(&[("email", "is blocked")]))),
            "reject"
        );
    }

    #[test]
    fn script_text_is_capped() {
        let long = "x".repeat(500);
        let Ok(Verdict::Spam(reason)) = decode(&json!({"action": "spam", "reason": long})) else {
            panic!("spam");
        };
        assert_eq!(reason.chars().count(), MAX_SCRIPT_TEXT, "reason capped");
    }

    #[test]
    fn bad_shapes_are_refused() {
        for value in [
            json!(true),
            json!("accept"),
            json!({}),
            json!({"action": "maybe"}),
            json!({"action": "reject"}),
            json!({"action": "reject", "errors": {}}),
            json!({"action": "reject", "errors": {"email": "is blocked"}}),
            json!({"action": "reject", "errors": {"email": []}}),
            json!({"action": "reject", "errors": {"email": [1]}}),
        ] {
            assert!(decode(&value).is_err(), "{value} is refused");
            assert!(check(&value).is_err(), "{value} fails the output check");
        }
    }
}
