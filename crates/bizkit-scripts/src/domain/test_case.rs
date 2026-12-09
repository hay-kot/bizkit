//! Saved test cases: an input, what the script should return and a canned
//! answer for `ctx.fetch`.

use std::collections::BTreeMap;

use bizkit_core::validate::{FieldErrors, check_name};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

/// The most cases a script can keep.
pub(crate) const MAX_CASES: usize = 20;
/// The largest serialized list of cases.
pub(crate) const MAX_CASES_BYTES: usize = 256 << 10;
/// The longest name of a test secret.
const MAX_SECRET_NAME_CHARS: usize = 64;
/// The longest body of a canned fetch answer.
pub(crate) const MAX_FETCH_BODY_BYTES: usize = 64 << 10;

/// What a case needs of the script's return value.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Expect {
    /// The run only has to end without an error. Use it on points that
    /// ignore the return value.
    #[default]
    Any,
    /// The return value must equal `output`, compared as JSON. A script
    /// that returns nothing returns `null`.
    Output {
        /// The expected return value.
        #[schema(value_type = Value)]
        output: Value,
    },
}

/// The answer every `ctx.fetch` call of a case gets. Nothing is sent.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FetchReply {
    /// The HTTP status, 100 to 599.
    pub status: u16,
    /// The response body, at most 64 KiB.
    #[serde(default)]
    pub body: String,
}

impl Default for FetchReply {
    fn default() -> Self {
        Self { status: 200, body: String::new() }
    }
}

/// One saved test of a script.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TestCase {
    /// A name, 1 to 120 characters, unique in the script.
    pub name: String,
    /// The script's first argument. The hook point's `sample` shows the
    /// shape.
    #[schema(value_type = Value)]
    pub input: Value,
    /// What the return value must be. `any` when left out.
    #[serde(default)]
    pub expect: Expect,
    /// Text that at least one log line must contain.
    #[serde(default)]
    pub logs_contain: Option<String>,
    /// The answer to `ctx.fetch`. `200` with an empty body when left out.
    #[serde(default)]
    pub fetch_reply: Option<FetchReply>,
    /// Test values for `ctx.secrets`, by name, in place of the `<NAME>`
    /// placeholder. Use them where the script needs a real shape, such as a
    /// URL. They are test data, not project secrets.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub secrets: BTreeMap<String, String>,
}

/// How a case ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Grade {
    Pass,
    /// The script ran and the result missed the expectation.
    Fail(String),
}

impl TestCase {
    /// Compares a finished run with the expectations of the case.
    pub(crate) fn grade(&self, output: Option<&Value>, logs: &[String]) -> Grade {
        if let Expect::Output { output: expected } = &self.expect {
            let actual = output.unwrap_or(&Value::Null);
            if actual != expected {
                return Grade::Fail(format!("expected the output {expected}, got {actual}"));
            }
        }
        if let Some(text) = &self.logs_contain
            && !logs.iter().any(|line| line.contains(text.as_str()))
        {
            return Grade::Fail(format!("no log line contains {text:?}"));
        }
        Grade::Pass
    }

    /// The canned fetch answer, with the default filled in.
    pub(crate) fn reply(&self) -> FetchReply {
        self.fetch_reply.clone().unwrap_or_default()
    }
}

/// Checks a whole list of cases: count, size, names and canned answers.
/// `sync` says whether the hook point's return value counts, so an `output`
/// expectation can only sit on a sync point.
pub(crate) fn check_cases(errors: &mut FieldErrors, field: &str, cases: &[TestCase], sync: bool) {
    if cases.len() > MAX_CASES {
        errors.add(field, format!("at most {MAX_CASES} cases"));
    }
    match serde_json::to_vec(cases) {
        Ok(bytes) if bytes.len() > MAX_CASES_BYTES => {
            errors.add(field, format!("the cases must be at most {} KiB", MAX_CASES_BYTES >> 10));
        }
        Ok(_) => {}
        Err(err) => errors.add(field, err.to_string()),
    }
    let mut seen = BTreeMap::new();
    for (index, case) in cases.iter().enumerate() {
        check_name(errors, &format!("{field}[{index}].name"), &case.name);
        if let Some(first) = seen.insert(case.name.trim().to_lowercase(), index) {
            errors.add(
                format!("{field}[{index}].name"),
                format!("is already the name of case {first}"),
            );
        }
        if !sync && matches!(case.expect, Expect::Output { .. }) {
            errors.add(
                format!("{field}[{index}].expect"),
                "the hook point ignores the return value, so only `any` fits",
            );
        }
        for name in case.secrets.keys() {
            if name.is_empty() || name.chars().count() > MAX_SECRET_NAME_CHARS {
                errors.add(
                    format!("{field}[{index}].secrets"),
                    format!("names must be 1 to {MAX_SECRET_NAME_CHARS} characters"),
                );
            }
        }
        if let Some(reply) = &case.fetch_reply {
            if !(100..=599).contains(&reply.status) {
                errors.add(format!("{field}[{index}].fetch_reply.status"), "must be 100 to 599");
            }
            if reply.body.len() > MAX_FETCH_BODY_BYTES {
                errors.add(
                    format!("{field}[{index}].fetch_reply.body"),
                    format!("must be at most {} KiB", MAX_FETCH_BODY_BYTES >> 10),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn case(name: &str) -> TestCase {
        TestCase {
            name: name.to_owned(),
            input: json!({}),
            expect: Expect::Any,
            logs_contain: None,
            fetch_reply: None,
            secrets: BTreeMap::new(),
        }
    }

    fn errors_of(cases: &[TestCase], sync: bool) -> FieldErrors {
        let mut errors = FieldErrors::default();
        check_cases(&mut errors, "cases", cases, sync);
        errors
    }

    #[test]
    fn a_list_of_cases_is_checked_for_count_size_and_names() {
        assert!(errors_of(&[case("a"), case("b")], true).is_empty());

        let many: Vec<_> = (0..=MAX_CASES).map(|i| case(&format!("case {i}"))).collect();
        assert!(errors_of(&many, true).as_map().contains_key("cases"), "21 cases");
        assert!(errors_of(&many[..MAX_CASES], true).is_empty(), "20 cases");

        let mut big = case("big");
        big.input = json!({ "text": "x".repeat(MAX_CASES_BYTES) });
        assert!(errors_of(&[big], true).as_map().contains_key("cases"), "over 256 KiB");

        let twice = errors_of(&[case("Same"), case(" same ")], true);
        assert!(twice.as_map().contains_key("cases[1].name"), "names are unique");
        assert!(errors_of(&[case(" ")], true).as_map().contains_key("cases[0].name"));
    }

    #[test]
    fn an_output_expectation_needs_a_point_that_returns_something() {
        let mut expecting = case("returns");
        expecting.expect = Expect::Output { output: json!(null) };
        assert!(errors_of(std::slice::from_ref(&expecting), true).is_empty());
        let errors = errors_of(&[expecting], false);
        assert!(errors.as_map().contains_key("cases[0].expect"));
    }

    #[test]
    fn test_secret_names_are_checked() {
        let mut named = case("secrets");
        named.secrets.insert("TOKEN".to_owned(), "x".to_owned());
        assert!(errors_of(std::slice::from_ref(&named), true).is_empty());
        named.secrets.insert(String::new(), "x".to_owned());
        assert!(errors_of(&[named], true).as_map().contains_key("cases[0].secrets"));
    }

    #[test]
    fn a_canned_fetch_answer_is_checked() {
        let mut bad = case("fetch");
        bad.fetch_reply =
            Some(FetchReply { status: 99, body: "x".repeat(MAX_FETCH_BODY_BYTES + 1) });
        let errors = errors_of(&[bad], true);
        assert!(errors.as_map().contains_key("cases[0].fetch_reply.status"));
        assert!(errors.as_map().contains_key("cases[0].fetch_reply.body"));
    }

    #[test]
    fn grading_compares_the_output_and_the_logs() {
        let mut expecting = case("output");
        expecting.expect = Expect::Output { output: json!({ "action": "accept" }) };
        expecting.logs_contain = Some("seen".to_owned());
        let logs = vec!["seen 1 field".to_owned()];
        assert_eq!(expecting.grade(Some(&json!({ "action": "accept" })), &logs), Grade::Pass);
        assert!(matches!(
            expecting.grade(Some(&json!({ "action": "spam" })), &logs),
            Grade::Fail(_)
        ));
        assert!(matches!(
            expecting.grade(Some(&json!({ "action": "accept" })), &[]),
            Grade::Fail(_)
        ));

        let mut nothing = case("nothing");
        nothing.expect = Expect::Output { output: Value::Null };
        assert_eq!(nothing.grade(None, &[]), Grade::Pass, "no return value is null");
        assert_eq!(case("any").grade(Some(&json!(1)), &[]), Grade::Pass);
    }

    #[test]
    fn cases_read_with_defaults_and_refuse_unknown_fields() {
        let read: TestCase = serde_json::from_value(json!({ "name": "n", "input": {} })).unwrap();
        assert_eq!(read, case("n"));
        let output: TestCase = serde_json::from_value(
            json!({ "name": "n", "input": 1, "expect": { "kind": "output", "output": [1] } }),
        )
        .unwrap();
        assert_eq!(output.expect, Expect::Output { output: json!([1]) });
        assert!(
            serde_json::from_value::<TestCase>(json!({ "name": "n", "input": 1, "x": 1 })).is_err()
        );
    }
}
