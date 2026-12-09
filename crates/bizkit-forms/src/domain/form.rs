//! Forms: names, public keys and where a submitter goes afterwards.

use bizkit_core::id_type;
use bizkit_core::time::UnixMillis;
use bizkit_core::validate::FieldErrors;
use rand::RngExt as _;
use serde::{Deserialize, Serialize};
use url::Url;
use utoipa::ToSchema;

use super::{FieldDef, SubmissionCounts};

id_type!(FormId, "The ID of a form.");

const MAX_REDIRECT_CHARS: usize = 2000;
const KEY_BYTES: usize = 16;
const CHALLENGE_KEY_BYTES: usize = 32;
/// The default `min_fill_ms` of a new form.
pub(crate) const DEFAULT_MIN_FILL_MS: u32 = 2000;
/// The largest `min_fill_ms`.
pub(crate) const MAX_MIN_FILL_MS: u32 = 600_000;

/// How a form tells people from bots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BotCheck {
    /// Only the `_gotcha` honeypot field. Works with plain HTML forms.
    #[default]
    Honeypot,
    /// The honeypot, plus an ALTCHA proof-of-work challenge that also
    /// enforces the minimum fill time. Needs the widget script.
    Challenge,
}

impl BotCheck {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Honeypot => "honeypot",
            Self::Challenge => "challenge",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        [Self::Honeypot, Self::Challenge].into_iter().find(|check| check.as_str() == text)
    }
}

/// A form as stored.
#[derive(Debug, Clone)]
pub(crate) struct StoredForm {
    pub id: FormId,
    pub public_key: String,
    pub name: String,
    pub enabled: bool,
    pub redirect_url: Option<String>,
    pub fields: Vec<FieldDef>,
    pub bot_check: BotCheck,
    pub min_fill_ms: u32,
    /// The HMAC key of the form's challenges. Never leaves the server.
    pub challenge_key: Option<String>,
    pub created_at: UnixMillis,
    pub updated_at: UnixMillis,
}

/// A form as the API shows it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct Form {
    /// The form ID.
    pub id: FormId,
    /// A display name.
    pub name: String,
    /// Whether the form takes submissions. A disabled form answers 404.
    pub enabled: bool,
    /// The random key in the form's public URL.
    pub public_key: String,
    /// Where a page posts to: `<public_url>/f/<public_key>`, or just the
    /// path when the server has no public URL configured.
    pub endpoint: String,
    /// Where the ALTCHA widget loads its challenge: `<endpoint>/challenge`.
    /// Only a form with `bot_check` `challenge` serves one.
    pub challenge_url: String,
    /// The fields the form accepts. Empty: every field is kept.
    pub fields: Vec<FieldDef>,
    /// The bot check.
    pub bot_check: BotCheck,
    /// With `challenge`: the least time in ms between loading the challenge
    /// and submitting.
    pub min_fill_ms: u32,
    /// Where a browser goes after a plain form post. Absent: a thank-you
    /// page.
    pub redirect_url: Option<String>,
    /// How many submissions the form holds in the inbox and in spam.
    pub counts: SubmissionCounts,
    /// When the newest inbox submission arrived. Absent when the inbox is
    /// empty.
    pub last_submission_at: Option<UnixMillis>,
    /// When it was created.
    pub created_at: UnixMillis,
    /// When it last changed.
    pub updated_at: UnixMillis,
}

/// What a form's submissions add to its API view.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FormStats {
    pub counts: SubmissionCounts,
    pub last_inbox_at: Option<UnixMillis>,
}

impl Form {
    /// The API view of `form`, with its endpoint under `public_url`.
    pub(crate) fn new(form: StoredForm, stats: FormStats, public_url: Option<&Url>) -> Self {
        let endpoint = match public_url {
            Some(base) => format!("{}/f/{}", base.as_str().trim_end_matches('/'), form.public_key),
            None => format!("/f/{}", form.public_key),
        };
        Self {
            id: form.id,
            name: form.name,
            enabled: form.enabled,
            public_key: form.public_key,
            challenge_url: format!("{endpoint}/challenge"),
            endpoint,
            fields: form.fields,
            bot_check: form.bot_check,
            min_fill_ms: form.min_fill_ms,
            redirect_url: form.redirect_url,
            counts: stats.counts,
            last_submission_at: stats.last_inbox_at,
            created_at: form.created_at,
            updated_at: form.updated_at,
        }
    }
}

/// A new random key: 128 bits as 32 hex characters, so it is URL-safe and
/// can't be guessed.
pub(crate) fn new_public_key() -> String {
    hex::encode(rand::rng().random::<[u8; KEY_BYTES]>())
}

/// A new random HMAC key for a form's challenges: 256 bits as hex.
pub(crate) fn new_challenge_key() -> String {
    hex::encode(rand::rng().random::<[u8; CHALLENGE_KEY_BYTES]>())
}

/// Turns the redirect URL an input carries into what is stored: an empty
/// text means none, anything else must be an absolute http(s) URL.
pub(crate) fn clean_redirect_url(errors: &mut FieldErrors, raw: Option<&str>) -> Option<String> {
    let text = raw?.trim();
    if text.is_empty() {
        return None;
    }
    if text.chars().count() > MAX_REDIRECT_CHARS {
        errors.add("redirect_url", format!("must be at most {MAX_REDIRECT_CHARS} characters"));
        return None;
    }
    match Url::parse(text) {
        Ok(url) if matches!(url.scheme(), "http" | "https") && url.has_host() => {
            Some(url.to_string())
        }
        _ => {
            errors.add("redirect_url", "must be an absolute http or https URL");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(raw: Option<&str>) -> (Option<String>, bool) {
        let mut errors = FieldErrors::default();
        let url = clean_redirect_url(&mut errors, raw);
        (url, errors.is_empty())
    }

    #[test]
    fn redirect_urls_must_be_absolute_http() {
        assert_eq!(clean(None), (None, true), "left out");
        assert_eq!(clean(Some("  ")), (None, true), "blank clears");
        assert_eq!(
            clean(Some("https://example.com/thanks")),
            (Some("https://example.com/thanks".to_owned()), true),
            "https"
        );
        for bad in ["/thanks", "javascript:alert(1)", "ftp://example.com/", "https://"] {
            assert_eq!(clean(Some(bad)), (None, false), "{bad} is refused");
        }
    }

    #[test]
    fn public_keys_are_random_hex() {
        let key = new_public_key();
        assert_eq!(key.len(), 32, "length");
        assert!(key.bytes().all(|b| b.is_ascii_hexdigit()), "hex only");
        assert_ne!(key, new_public_key(), "random");
    }

    #[test]
    fn challenge_keys_are_random_and_long() {
        let key = new_challenge_key();
        assert_eq!(key.len(), 64, "32 bytes as hex");
        assert_ne!(key, new_challenge_key(), "random");
    }

    #[test]
    fn bot_checks_round_trip() {
        for check in [BotCheck::Honeypot, BotCheck::Challenge] {
            assert_eq!(BotCheck::parse(check.as_str()), Some(check));
        }
        assert_eq!(BotCheck::parse("other"), None);
    }

    #[test]
    fn endpoints_follow_the_public_url() {
        let stored = StoredForm {
            id: FormId::new(),
            public_key: "abc".to_owned(),
            name: "Contact".to_owned(),
            enabled: true,
            redirect_url: None,
            fields: Vec::new(),
            bot_check: BotCheck::Honeypot,
            min_fill_ms: 0,
            challenge_key: None,
            created_at: UnixMillis(0),
            updated_at: UnixMillis(0),
        };
        let base: Url = "https://bizkit.example.com/".parse().unwrap();
        assert_eq!(
            Form::new(stored.clone(), FormStats::default(), Some(&base)).endpoint,
            "https://bizkit.example.com/f/abc",
            "absolute"
        );
        assert_eq!(
            Form::new(stored.clone(), FormStats::default(), None).endpoint,
            "/f/abc",
            "relative"
        );
        assert_eq!(
            Form::new(stored, FormStats::default(), None).challenge_url,
            "/f/abc/challenge",
            "challenge"
        );
    }
}
