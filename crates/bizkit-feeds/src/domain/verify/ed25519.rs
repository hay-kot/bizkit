//! An Ed25519 signature over a template, as Discord and Standard Webhooks v2a
//! sign.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bizkit_core::time::UnixMillis;
use bizkit_core::validate::FieldErrors;
use ed25519_dalek::{Signature, VerifyingKey};
use http::HeaderMap;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use utoipa::ToSchema;

use super::crypto::{SignatureEncoding, standard_webhooks_signatures};
use super::template::{Fields, Template};
use super::{Rejection, check_fresh, check_header_name, check_tolerance, header_text};
use crate::domain::presets::Preset;
use crate::domain::verifier::check_secrets;

/// How the signature header is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Ed25519Format {
    /// The whole header value is the signature.
    Plain,
    /// Standard Webhooks: space-separated `v2a,<base64>` entries.
    StandardWebhooks,
}

/// What is hashed before the signature covers it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Prehash {
    /// The rendered template is signed as is, as Discord does.
    #[default]
    None,
    /// The signature covers the raw 32 bytes of the template's SHA-256, as
    /// Standard Webhooks v2a does.
    Sha256,
}

impl Prehash {
    // serde's `skip_serializing_if` passes a reference.
    #[expect(clippy::trivially_copy_pass_by_ref, reason = "the signature serde requires")]
    const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    fn apply(self, message: Vec<u8>) -> Vec<u8> {
        match self {
            Self::None => message,
            Self::Sha256 => Sha256::digest(&message).to_vec(),
        }
    }
}

/// A signature checked with a public key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct Ed25519 {
    /// The header that carries the signature.
    pub signature_header: String,
    /// The header that carries the timestamp, in unix seconds.
    pub timestamp_header: String,
    /// The signed text. Placeholders: `{timestamp}`, `{id}`, `{endpoint_id}`
    /// and `{body}`.
    pub template: String,
    /// A text the sender knows the feed by, for `{endpoint_id}`. Required
    /// when the template uses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint_id: Option<String>,
    /// The header that carries the delivery ID for `{id}`. Required when the
    /// template uses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_header: Option<String>,
    /// How the signature bytes are written (`plain` format only; the
    /// Standard Webhooks format is base64).
    pub encoding: SignatureEncoding,
    /// The layout of the signature header.
    pub format: Ed25519Format,
    /// What is hashed before signing. `none` when left out. The
    /// `standard_webhooks` format needs `sha256`.
    #[serde(default, skip_serializing_if = "Prehash::is_none")]
    pub prehash: Prehash,
    /// How far the timestamp may be from the server clock, in seconds. Not
    /// checked when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance_secs: Option<u32>,
    /// Names of project secrets that hold public keys: 64 hex characters,
    /// base64, or `whpk_` followed by base64.
    pub public_keys: Vec<String>,
    /// The preset this config came from, kept as a label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<Preset>,
}

impl Ed25519 {
    pub(crate) fn check(&self, errors: &mut FieldErrors, field: &str) {
        match Template::parse(&self.template, true) {
            Err(message) => errors.add(format!("{field}.template"), message),
            Ok(template) => {
                if template.uses_id() != self.id_header.is_some() {
                    errors.add(
                        format!("{field}.id_header"),
                        "must be set exactly when the template uses {id}",
                    );
                }
                if template.uses_endpoint_id() != self.endpoint_id.is_some() {
                    errors.add(
                        format!("{field}.endpoint_id"),
                        "must be set exactly when the template uses {endpoint_id}",
                    );
                }
            }
        }
        check_header_name(errors, &format!("{field}.signature_header"), &self.signature_header);
        check_header_name(errors, &format!("{field}.timestamp_header"), &self.timestamp_header);
        if let Some(name) = &self.id_header {
            check_header_name(errors, &format!("{field}.id_header"), name);
        }
        if self.format == Ed25519Format::StandardWebhooks
            && self.encoding != SignatureEncoding::Base64
        {
            errors.add(format!("{field}.encoding"), "must be base64 for `standard_webhooks`");
        }
        if self.format == Ed25519Format::StandardWebhooks && self.prehash != Prehash::Sha256 {
            errors.add(format!("{field}.prehash"), "must be sha256 for `standard_webhooks`");
        }
        check_tolerance(errors, &format!("{field}.tolerance_secs"), self.tolerance_secs);
        check_secrets(errors, &format!("{field}.public_keys"), &self.public_keys);
    }

    pub(crate) fn verify(
        &self,
        headers: &HeaderMap,
        body: &[u8],
        secrets: &BTreeMap<&str, &str>,
        now: UnixMillis,
    ) -> Result<String, Rejection> {
        let signature_text =
            header_text(headers, &self.signature_header).ok_or(Rejection::NoSignature)?;
        let signatures: Vec<Signature> = match self.format {
            Ed25519Format::Plain => vec![self.encoding.decode(signature_text)],
            Ed25519Format::StandardWebhooks => {
                standard_webhooks_signatures(signature_text, "v2a").into_iter().map(Some).collect()
            }
        }
        .into_iter()
        .filter_map(|bytes| Signature::from_slice(&bytes?).ok())
        .collect();
        if signatures.is_empty() {
            return Err(Rejection::NoSignature);
        }
        let timestamp =
            header_text(headers, &self.timestamp_header).ok_or(Rejection::NoTimestamp)?;
        if let Some(tolerance) = self.tolerance_secs {
            check_fresh(timestamp, now, tolerance)?;
        }
        let id = match &self.id_header {
            Some(name) => header_text(headers, name).ok_or(Rejection::NoId)?,
            None => "",
        };
        let template = Template::parse(&self.template, true).map_err(|_| Rejection::NoMatch)?;
        let message = self.prehash.apply(template.render(&Fields {
            timestamp,
            id,
            endpoint_id: self.endpoint_id.as_deref().unwrap_or(""),
            body,
        }));
        for name in &self.public_keys {
            let Some(key) = secrets.get(name.as_str()).and_then(|text| parse_public_key(text))
            else {
                continue;
            };
            if signatures.iter().any(|signature| key.verify_strict(&message, signature).is_ok()) {
                return Ok(format!("ed25519:{name}"));
            }
        }
        Err(Rejection::NoMatch)
    }
}

fn parse_public_key(text: &str) -> Option<VerifyingKey> {
    let text = text.trim();
    let bytes = if let Some(encoded) = text.strip_prefix("whpk_") {
        STANDARD.decode(encoded).ok()?
    } else if text.len() == 64 {
        hex::decode(text).ok()?
    } else {
        STANDARD.decode(text).ok()?
    };
    VerifyingKey::from_bytes(&bytes.try_into().ok()?).ok()
}
