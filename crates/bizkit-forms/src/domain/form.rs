//! Forms: names, public keys and where a submitter goes afterwards.

use bizkit_core::id_type;
use bizkit_core::time::UnixMillis;
use bizkit_core::validate::FieldErrors;
use rand::RngExt as _;
use serde::Serialize;
use url::Url;
use utoipa::ToSchema;

id_type!(FormId, "The ID of a form.");

const MAX_REDIRECT_CHARS: usize = 2000;
const KEY_BYTES: usize = 16;

/// A form as stored.
#[derive(Debug, Clone)]
pub(crate) struct StoredForm {
    pub id: FormId,
    pub public_key: String,
    pub name: String,
    pub enabled: bool,
    pub redirect_url: Option<String>,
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
    /// Where a browser goes after a plain form post. Absent: a thank-you
    /// page.
    pub redirect_url: Option<String>,
    /// When it was created.
    pub created_at: UnixMillis,
    /// When it last changed.
    pub updated_at: UnixMillis,
}

impl Form {
    /// The API view of `form`, with its endpoint under `public_url`.
    pub(crate) fn new(form: StoredForm, public_url: Option<&Url>) -> Self {
        let endpoint = match public_url {
            Some(base) => format!("{}/f/{}", base.as_str().trim_end_matches('/'), form.public_key),
            None => format!("/f/{}", form.public_key),
        };
        Self {
            id: form.id,
            name: form.name,
            enabled: form.enabled,
            public_key: form.public_key,
            endpoint,
            redirect_url: form.redirect_url,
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
    fn endpoints_follow_the_public_url() {
        let stored = StoredForm {
            id: FormId::new(),
            public_key: "abc".to_owned(),
            name: "Contact".to_owned(),
            enabled: true,
            redirect_url: None,
            created_at: UnixMillis(0),
            updated_at: UnixMillis(0),
        };
        let base: Url = "https://bizkit.example.com/".parse().unwrap();
        assert_eq!(
            Form::new(stored.clone(), Some(&base)).endpoint,
            "https://bizkit.example.com/f/abc",
            "absolute"
        );
        assert_eq!(Form::new(stored, None).endpoint, "/f/abc", "relative");
    }
}
