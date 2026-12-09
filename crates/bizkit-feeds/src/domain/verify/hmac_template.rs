//! An HMAC over a template of timestamp, delivery ID and body, as Stripe,
//! Slack and Standard Webhooks sign.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bizkit_core::time::UnixMillis;
use bizkit_core::validate::FieldErrors;
use http::HeaderMap;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::crypto::{Algorithm, SignatureEncoding, hmac_matches, standard_webhooks_signatures};
use super::hmac_body::check_prefix;
use super::template::{Fields, Template};
use super::{
    DEFAULT_TOLERANCE_SECS, Rejection, check_fresh, check_header_name, check_tolerance, header_text,
};
use crate::domain::presets::Preset;
use crate::domain::verifier::check_secrets;

/// How the signature header is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SignatureFormat {
    /// The whole header value is the signature.
    Plain,
    /// The header value is `prefix` followed by the signature.
    Prefixed,
    /// Stripe's `t=<timestamp>,v1=<signature>,v1=<signature>`. The timestamp
    /// comes from the header.
    Stripe,
    /// Standard Webhooks: space-separated `v1,<base64>` entries.
    StandardWebhooks,
}

/// Where the signed timestamp comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TimestampSource {
    /// A request header holding unix seconds.
    Header(String),
    /// The signature header itself (`stripe` format).
    Signature,
}

/// The signature header of an HMAC template verifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct SignatureHeader {
    /// The header that carries the signature.
    pub header: String,
    /// The layout of its value.
    pub format: SignatureFormat,
    /// For `prefixed`: the text before the signature, such as `v0=`.
    #[serde(default)]
    pub prefix: String,
}

/// How the secret text turns into key bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SecretEncoding {
    /// The secret's own bytes.
    #[default]
    Raw,
    /// The secret is base64 text.
    Base64,
    /// The secret is `whsec_` followed by base64 (Standard Webhooks). The
    /// prefix may be left off.
    Whsec,
}

impl SecretEncoding {
    fn key(self, secret: &str) -> Option<Vec<u8>> {
        match self {
            Self::Raw => Some(secret.as_bytes().to_vec()),
            Self::Base64 => STANDARD.decode(secret.trim()).ok(),
            Self::Whsec => {
                let text = secret.trim();
                STANDARD.decode(text.strip_prefix("whsec_").unwrap_or(text)).ok()
            }
        }
    }
}

/// A signature over a template, with a timestamp that must be recent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct HmacTemplate {
    /// The hash.
    pub algorithm: Algorithm,
    /// How the signature bytes are written.
    pub encoding: SignatureEncoding,
    /// The signed text. Placeholders: `{timestamp}`, `{id}` and `{body}`.
    pub template: String,
    /// The signature header.
    pub signature: SignatureHeader,
    /// Where the timestamp comes from.
    pub timestamp: TimestampSource,
    /// The header that carries the delivery ID for `{id}`. Required when the
    /// template uses `{id}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_header: Option<String>,
    /// How far the timestamp may be from the server clock, in seconds. 300
    /// when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance_secs: Option<u32>,
    /// How the secrets turn into keys. `raw` when left out.
    #[serde(default)]
    pub secret_encoding: SecretEncoding,
    /// Names of project secrets that may hold the key.
    pub secrets: Vec<String>,
    /// The preset this config came from, kept as a label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<Preset>,
}

impl HmacTemplate {
    pub(crate) fn check(&self, errors: &mut FieldErrors, field: &str) {
        match Template::parse(&self.template, false) {
            Err(message) => errors.add(format!("{field}.template"), message),
            Ok(template) => {
                if template.uses_id() != self.id_header.is_some() {
                    errors.add(
                        format!("{field}.id_header"),
                        "must be set exactly when the template uses {id}",
                    );
                }
            }
        }
        check_header_name(errors, &format!("{field}.signature.header"), &self.signature.header);
        let format = self.signature.format;
        if format == SignatureFormat::Prefixed {
            check_prefix(errors, &format!("{field}.signature.prefix"), &self.signature.prefix);
            if self.signature.prefix.is_empty() {
                errors.add(format!("{field}.signature.prefix"), "is required for `prefixed`");
            }
        } else if !self.signature.prefix.is_empty() {
            errors.add(format!("{field}.signature.prefix"), "only applies to `prefixed`");
        }
        if format == SignatureFormat::StandardWebhooks && self.encoding != SignatureEncoding::Base64
        {
            errors.add(format!("{field}.encoding"), "must be base64 for `standard_webhooks`");
        }
        match (&self.timestamp, format) {
            (TimestampSource::Signature, SignatureFormat::Stripe) => {}
            (TimestampSource::Signature, _) => errors
                .add(format!("{field}.timestamp"), "can come from the signature only for `stripe`"),
            (TimestampSource::Header(_), SignatureFormat::Stripe) => errors
                .add(format!("{field}.timestamp"), "must come from the signature for `stripe`"),
            (TimestampSource::Header(name), _) => {
                check_header_name(errors, &format!("{field}.timestamp.header"), name);
            }
        }
        if let Some(name) = &self.id_header {
            check_header_name(errors, &format!("{field}.id_header"), name);
        }
        check_tolerance(errors, &format!("{field}.tolerance_secs"), self.tolerance_secs);
        check_secrets(errors, &format!("{field}.secrets"), &self.secrets);
    }

    pub(crate) fn verify(
        &self,
        headers: &HeaderMap,
        body: &[u8],
        secrets: &BTreeMap<&str, &str>,
        now: UnixMillis,
    ) -> Result<String, Rejection> {
        let signature_text =
            header_text(headers, &self.signature.header).ok_or(Rejection::NoSignature)?;
        let parsed = self.parse_signature(signature_text).ok_or(Rejection::NoSignature)?;
        let timestamp = match &self.timestamp {
            TimestampSource::Header(name) => header_text(headers, name),
            TimestampSource::Signature => parsed.timestamp,
        }
        .ok_or(Rejection::NoTimestamp)?;
        check_fresh(timestamp, now, self.tolerance_secs.unwrap_or(DEFAULT_TOLERANCE_SECS))?;
        let id = match &self.id_header {
            Some(name) => header_text(headers, name).ok_or(Rejection::NoId)?,
            None => "",
        };
        let template = Template::parse(&self.template, false).map_err(|_| Rejection::NoMatch)?;
        let message = template.render(&Fields { timestamp, id, endpoint_id: "", body });
        for name in &self.secrets {
            let Some(key) = secrets.get(name.as_str()).and_then(|s| self.secret_encoding.key(s))
            else {
                continue;
            };
            if hmac_matches(self.algorithm, &key, &message, &parsed.candidates) {
                return Ok(format!("hmac_template:{name}"));
            }
        }
        Err(Rejection::NoMatch)
    }

    fn parse_signature<'a>(&self, text: &'a str) -> Option<ParsedSignature<'a>> {
        let (timestamp, candidates) = match self.signature.format {
            SignatureFormat::Plain => (None, vec![self.encoding.decode(text)?]),
            SignatureFormat::Prefixed => {
                let encoded = text.strip_prefix(self.signature.prefix.as_str())?;
                (None, vec![self.encoding.decode(encoded)?])
            }
            SignatureFormat::Stripe => {
                let mut timestamp = None;
                let mut candidates = Vec::new();
                for (key, value) in text.split(',').filter_map(|pair| pair.trim().split_once('=')) {
                    match key {
                        "t" => timestamp = Some(value),
                        "v1" => candidates.extend(self.encoding.decode(value)),
                        _ => {}
                    }
                }
                (timestamp, candidates)
            }
            SignatureFormat::StandardWebhooks => (None, standard_webhooks_signatures(text, "v1")),
        };
        (!candidates.is_empty()).then_some(ParsedSignature { timestamp, candidates })
    }
}

struct ParsedSignature<'a> {
    timestamp: Option<&'a str>,
    candidates: Vec<Vec<u8>>,
}
