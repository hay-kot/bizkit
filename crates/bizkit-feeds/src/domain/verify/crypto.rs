//! Signature primitives shared by the verifier kinds.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use utoipa::ToSchema;

/// The hash of an HMAC verifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Algorithm {
    /// HMAC-SHA1, for older senders.
    Sha1,
    /// HMAC-SHA256.
    Sha256,
    /// HMAC-SHA512.
    Sha512,
}

/// How a header spells the signature bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SignatureEncoding {
    /// Lowercase or uppercase hex.
    Hex,
    /// Standard base64 with padding.
    Base64,
}

impl SignatureEncoding {
    pub(crate) fn decode(self, text: &str) -> Option<Vec<u8>> {
        match self {
            Self::Hex => hex::decode(text).ok(),
            Self::Base64 => STANDARD.decode(text).ok(),
        }
    }
}

/// True when the HMAC of `message` under `key` equals any of `candidates`.
/// Each comparison is constant time (`Mac::verify_slice`).
pub(crate) fn hmac_matches(
    algorithm: Algorithm,
    key: &[u8],
    message: &[u8],
    candidates: &[Vec<u8>],
) -> bool {
    match algorithm {
        Algorithm::Sha1 => any_match::<Hmac<Sha1>>(key, message, candidates),
        Algorithm::Sha256 => any_match::<Hmac<Sha256>>(key, message, candidates),
        Algorithm::Sha512 => any_match::<Hmac<Sha512>>(key, message, candidates),
    }
}

fn any_match<M: Mac + KeyInit>(key: &[u8], message: &[u8], candidates: &[Vec<u8>]) -> bool {
    candidates.iter().fold(false, |found, candidate| {
        let ok = M::new_from_slice(key).is_ok_and(|mut mac| {
            mac.update(message);
            mac.verify_slice(candidate).is_ok()
        });
        found | ok
    })
}

/// The base64 signatures in a Standard Webhooks header such as
/// `v1,<b64> v1,<b64>`, for the entries with this `version`. Entries with
/// another version or bad base64 are skipped, so a sender may add versions.
pub(crate) fn standard_webhooks_signatures(header: &str, version: &str) -> Vec<Vec<u8>> {
    header
        .split_ascii_whitespace()
        .filter_map(|entry| entry.split_once(','))
        .filter(|(v, _)| *v == version)
        .filter_map(|(_, signature)| STANDARD.decode(signature).ok())
        .collect()
}
