//! The decision pipeline on a raw submission: honeypot, then the ALTCHA
//! proof, then the `forms.pre_validate` verdict, then field validation. The
//! route gathers each input and acts on the decision; nothing here does I/O.

use std::collections::BTreeMap;

use bizkit_core::time::UnixMillis;
use bizkit_core::validate::FieldErrors;

use super::altcha::{self, ALTCHA_FIELD, ChallengeSettings, VerifiedProof};
use super::fields::{self, FieldDef};
use super::verdict::Verdict;
use super::{FieldValue, SubmissionStatus};

/// The hidden field real visitors leave empty and bots fill.
const HONEYPOT: &str = "_gotcha";
/// The reason stored for a proof that was already used.
const REPLAYED: &str = "replayed";

/// What the bot checks found, before any script runs.
#[derive(Debug)]
pub(crate) struct Screened {
    spam_reason: Option<String>,
    proof: Option<VerifiedProof>,
}

impl Screened {
    /// Whether the submission passed the bot checks, so the pre-validate
    /// script gets to see it.
    pub(crate) const fn is_clean(&self) -> bool {
        self.spam_reason.is_none()
    }
}

/// What the checks decided before anything is written.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Decision {
    pub status: SubmissionStatus,
    pub spam_reason: Option<String>,
    pub data: BTreeMap<String, FieldValue>,
    /// A verified challenge the caller must record as used.
    pub proof: Option<VerifiedProof>,
    /// Every non-control field, for a submission that turns out to be spam
    /// after validation already shaped `data`.
    all_fields: BTreeMap<String, FieldValue>,
}

impl Decision {
    /// Turns an inbox decision into spam because its challenge was already
    /// used. Spam keeps every field, as the other spam does.
    pub(crate) fn mark_replayed(&mut self) {
        self.status = SubmissionStatus::Spam;
        self.spam_reason = Some(REPLAYED.to_owned());
        self.data = std::mem::take(&mut self.all_fields);
    }
}

/// Runs the honeypot and, when `challenge` is set (challenge mode), the
/// ALTCHA proof. A filled honeypot skips the proof.
pub(crate) fn screen(
    raw: &BTreeMap<String, Vec<String>>,
    challenge: Option<ChallengeSettings<'_>>,
    now: UnixMillis,
) -> Screened {
    let caught =
        raw.get(HONEYPOT).is_some_and(|values| values.iter().any(|v| !v.trim().is_empty()));
    if caught {
        return Screened { spam_reason: Some("honeypot".to_owned()), proof: None };
    }
    let Some(settings) = challenge else { return Screened { spam_reason: None, proof: None } };
    let posted = raw.get(ALTCHA_FIELD).and_then(|values| values.first()).map(String::as_str);
    match altcha::verify(settings, posted, now) {
        Ok(proof) => Screened { spam_reason: None, proof: Some(proof) },
        Err(err) => Screened { spam_reason: Some(err.reason().to_owned()), proof: None },
    }
}

/// Decides one submission. Spam skips validation and keeps every field. The
/// verdict only counts for a submission that passed the bot checks.
///
/// # Errors
///
/// The field errors of a script's `reject` or of validation.
pub(crate) fn decide(
    raw: BTreeMap<String, Vec<String>>,
    defs: &[FieldDef],
    screened: Screened,
    verdict: Verdict,
) -> Result<Decision, FieldErrors> {
    let Screened { spam_reason, proof } = screened;
    let spam_reason = match (spam_reason, verdict) {
        (None, Verdict::Reject(errors)) => return Err(errors),
        (Some(reason), _) | (None, Verdict::Spam(reason)) => Some(reason),
        (None, Verdict::Accept) => None,
    };
    if spam_reason.is_some() {
        let data = fields::keep_all(raw);
        let status = SubmissionStatus::Spam;
        return Ok(Decision { status, spam_reason, data, proof, all_fields: BTreeMap::new() });
    }
    let all_fields = fields::keep_all(raw.clone());
    let data = fields::validate(defs, raw)?;
    Ok(Decision { status: SubmissionStatus::Inbox, spam_reason: None, data, proof, all_fields })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::fields::FieldKind;
    use super::*;

    const NOW: UnixMillis = UnixMillis(1_800_000_000_000);

    fn raw(pairs: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
        pairs
            .iter()
            .map(|(name, values)| {
                ((*name).to_owned(), values.iter().map(|v| (*v).to_owned()).collect())
            })
            .collect()
    }

    fn email_def() -> FieldDef {
        FieldDef {
            name: "email".to_owned(),
            label: None,
            kind: FieldKind::Email,
            required: true,
            max_length: None,
            options: Vec::new(),
            multiple: false,
        }
    }

    fn settings() -> ChallengeSettings<'static> {
        ChallengeSettings {
            form_id: "0190a5d0-0000-7000-8000-000000000001".parse().unwrap(),
            key: "key",
            max_number: 100,
            min_fill_ms: 2000,
        }
    }

    fn clean(raw: &BTreeMap<String, Vec<String>>) -> Screened {
        screen(raw, None, NOW)
    }

    #[test]
    fn every_field_is_kept_and_control_fields_are_dropped() {
        let fields = raw(&[
            ("name", &[" Ada "]),
            ("topics", &["a", "b"]),
            ("blank", &["  "]),
            ("_gotcha", &[""]),
            ("_next", &["x"]),
        ]);
        let screened = clean(&fields);
        assert!(screened.is_clean(), "no honeypot hit");
        let decision = decide(fields, &[], screened, Verdict::Accept).unwrap();
        assert_eq!(decision.status, SubmissionStatus::Inbox, "status");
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
    fn a_filled_honeypot_is_spam_that_skips_validation() {
        let fields = raw(&[("name", &["Bot"]), ("_gotcha", &["gotcha"])]);
        let screened = clean(&fields);
        assert!(!screened.is_clean(), "caught");
        let decision = decide(fields, &[email_def()], screened, Verdict::Accept).unwrap();
        assert_eq!(decision.status, SubmissionStatus::Spam, "status");
        assert_eq!(decision.spam_reason.as_deref(), Some("honeypot"), "reason");
        assert!(decision.data.contains_key("name") && !decision.data.contains_key("_gotcha"));
    }

    #[test]
    fn a_verdict_is_ignored_for_spam_the_bot_checks_caught() {
        let fields = raw(&[("_gotcha", &["x"])]);
        let reject = Verdict::Reject({
            let mut errors = FieldErrors::default();
            errors.add("x", "no");
            errors
        });
        let decision = decide(fields.clone(), &[], clean(&fields), reject).unwrap();
        assert_eq!(decision.spam_reason.as_deref(), Some("honeypot"), "still spam");
    }

    #[test]
    fn a_spam_verdict_stores_every_field_without_validating() {
        let fields = raw(&[("anything", &["x"])]);
        let verdict = Verdict::Spam("casino".to_owned());
        let decision = decide(fields.clone(), &[email_def()], clean(&fields), verdict).unwrap();
        assert_eq!(decision.status, SubmissionStatus::Spam, "status");
        assert_eq!(decision.spam_reason.as_deref(), Some("casino"), "reason");
        assert_eq!(decision.data.len(), 1, "kept");
    }

    #[test]
    fn a_reject_verdict_returns_its_errors_before_validation() {
        let fields = raw(&[("email", &["not an address"])]);
        let mut errors = FieldErrors::default();
        errors.add("email", "is blocked");
        let err =
            decide(fields.clone(), &[email_def()], clean(&fields), Verdict::Reject(errors.clone()))
                .unwrap_err();
        assert_eq!(err, errors, "the script's errors, not the format error");
    }

    #[test]
    fn validation_failures_come_back_as_errors() {
        let fields = raw(&[("email", &["nope"])]);
        let err =
            decide(fields.clone(), &[email_def()], clean(&fields), Verdict::Accept).unwrap_err();
        assert_eq!(err.as_map()["email"], ["must be an email address"]);
    }

    #[test]
    fn challenge_mode_needs_a_proof_after_the_fill_time() {
        let issued = altcha::issue(settings(), NOW, ([1; 16], 5));
        let proof = altcha::solve(&issued);
        let with_proof = raw(&[("email", &["a@b.io"]), ("altcha", &[&proof])]);
        let later = NOW.plus(Duration::from_secs(3));

        let missing = screen(&raw(&[("email", &["a@b.io"])]), Some(settings()), later);
        assert!(!missing.is_clean(), "no proof");
        let fast = screen(&with_proof, Some(settings()), NOW);
        assert!(!fast.is_clean(), "too fast");
        let good = screen(&with_proof, Some(settings()), later);
        assert!(good.is_clean(), "verified");
        let decision = decide(with_proof, &[], good, Verdict::Accept).unwrap();
        assert_eq!(decision.status, SubmissionStatus::Inbox, "status");
        assert_eq!(decision.proof.map(|p| p.challenge), Some(issued.challenge), "to record");
        assert!(!decision.data.contains_key("altcha"), "the proof is not stored");
    }

    #[test]
    fn a_replayed_proof_turns_the_decision_into_spam_with_every_field() {
        let mut email = email_def();
        email.required = false;
        let fields = raw(&[("email", &["a@b.io"]), ("extra", &["kept"])]);
        let mut decision =
            decide(fields.clone(), &[email], clean(&fields), Verdict::Accept).unwrap();
        assert!(!decision.data.contains_key("extra"), "validation dropped it");
        decision.mark_replayed();
        assert_eq!(decision.status, SubmissionStatus::Spam, "status");
        assert_eq!(decision.spam_reason.as_deref(), Some("replayed"), "reason");
        assert!(decision.data.contains_key("extra"), "spam keeps every field");
    }
}
