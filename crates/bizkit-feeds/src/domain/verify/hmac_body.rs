//! An HMAC of the raw body in one header.

use std::collections::BTreeMap;

use bizkit_core::validate::FieldErrors;
use http::HeaderMap;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::crypto::{Algorithm, SignatureEncoding, hmac_matches};
use super::{Rejection, check_header_name, header_text};
use crate::domain::presets::Preset;
use crate::domain::verifier::check_secrets;

/// The longest signature prefix, such as `sha256=`.
pub(super) const MAX_PREFIX_CHARS: usize = 32;

/// A signature over the raw body, such as GitHub's `X-Hub-Signature-256`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct HmacBody {
    /// The header that carries the signature.
    pub header: String,
    /// The hash: `sha1`, `sha256` or `sha512`.
    pub algorithm: Algorithm,
    /// How the header spells the signature.
    pub encoding: SignatureEncoding,
    /// Text the header value starts with before the signature, such as
    /// `sha256=`. Empty when left out.
    #[serde(default)]
    pub prefix: String,
    /// Names of project secrets that may hold the key. A delivery passes when
    /// any of them matches, so rotation is: add the new name, later remove
    /// the old one.
    pub secrets: Vec<String>,
    /// The preset this config came from, kept as a label. Changing a preset
    /// later never changes a stored feed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<Preset>,
}

impl HmacBody {
    pub(crate) fn check(&self, errors: &mut FieldErrors, field: &str) {
        check_header_name(errors, &format!("{field}.header"), &self.header);
        check_prefix(errors, &format!("{field}.prefix"), &self.prefix);
        check_secrets(errors, &format!("{field}.secrets"), &self.secrets);
    }

    pub(crate) fn verify(
        &self,
        headers: &HeaderMap,
        body: &[u8],
        secrets: &BTreeMap<&str, &str>,
    ) -> Result<String, Rejection> {
        let signature = header_text(headers, &self.header)
            .and_then(|value| value.strip_prefix(self.prefix.as_str()))
            .and_then(|encoded| self.encoding.decode(encoded))
            .ok_or(Rejection::NoSignature)?;
        let candidates = [signature];
        // A secret that is missing counts as no match, so the other listed
        // secrets still work during a rotation.
        for name in &self.secrets {
            let Some(secret) = secrets.get(name.as_str()) else { continue };
            if hmac_matches(self.algorithm, secret.as_bytes(), body, &candidates) {
                return Ok(format!("hmac_body:{name}"));
            }
        }
        Err(Rejection::NoMatch)
    }
}

pub(super) fn check_prefix(errors: &mut FieldErrors, field: &str, prefix: &str) {
    if prefix.chars().count() > MAX_PREFIX_CHARS || !prefix.is_ascii() {
        errors.add(field, format!("must be ASCII, at most {MAX_PREFIX_CHARS} characters"));
    }
}
