//! Checking a delivery against a verifier. One file per kind of verifier.

mod crypto;
mod ed25519;
mod hmac_body;
mod hmac_template;
mod static_token;
mod template;

use std::collections::BTreeMap;

use bizkit_core::time::UnixMillis;
use bizkit_core::validate::FieldErrors;
use http::HeaderMap;

pub(crate) use self::crypto::{Algorithm, SignatureEncoding};
pub(crate) use self::ed25519::{Ed25519, Ed25519Format, Prehash};
pub(crate) use self::hmac_body::HmacBody;
pub(crate) use self::hmac_template::{
    HmacTemplate, SecretEncoding, SignatureFormat, SignatureHeader, TimestampSource,
};
pub(crate) use self::static_token::StaticToken;
use super::verifier::Verifier;

/// How far a signed timestamp may be from the server clock when a verifier
/// does not say.
pub(super) const DEFAULT_TOLERANCE_SECS: u32 = 300;

/// The longest tolerance a verifier may set: one day.
const MAX_TOLERANCE_SECS: u32 = 86_400;

/// Why a delivery failed verification. It goes to the log and to
/// `feeds.test_verify`, never to the sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rejection {
    /// The signature header is missing, has the wrong prefix or doesn't decode.
    NoSignature,
    /// The timestamp header is missing or isn't unix seconds.
    NoTimestamp,
    /// The delivery ID header is missing.
    NoId,
    /// The timestamp is further from the server clock than the tolerance.
    Stale,
    /// No listed secret produced the signature, or none of them opened.
    NoMatch,
    /// The verifier is a script, which runs only on live deliveries.
    Script,
}

impl Rejection {
    /// A sentence for `feeds.test_verify`.
    pub(crate) const fn reason(self) -> &'static str {
        match self {
            Self::NoSignature => "the signature header is missing or has the wrong format",
            Self::NoTimestamp => "the timestamp is missing or is not unix seconds",
            Self::NoId => "the delivery ID header is missing",
            Self::Stale => "the timestamp is outside the tolerance",
            Self::NoMatch => "no listed secret produced this signature",
            Self::Script => "a script verifier runs only on live deliveries",
        }
    }
}

impl Verifier {
    /// True when [`Verifier::verify`] reads secrets.
    pub(crate) const fn needs_secrets(&self) -> bool {
        !matches!(self, Self::None | Self::Script)
    }

    /// Checks the delivery's raw headers and raw body. `secrets` are the
    /// project's opened secret values by name; `now` is the platform clock.
    /// Returns what vouched for the delivery, as `<kind>:<secret name>`, for
    /// the event's `verified_by`.
    ///
    /// # Errors
    ///
    /// The reason the delivery failed.
    pub(crate) fn verify(
        &self,
        headers: &HeaderMap,
        body: &[u8],
        secrets: &BTreeMap<&str, &str>,
        now: UnixMillis,
    ) -> Result<String, Rejection> {
        match self {
            Self::None => Ok("none".to_owned()),
            Self::StaticToken(config) => config.verify(headers, secrets),
            Self::HmacBody(config) => config.verify(headers, body, secrets),
            Self::HmacTemplate(config) => config.verify(headers, body, secrets, now),
            Self::Ed25519(config) => config.verify(headers, body, secrets, now),
            Self::Script => Err(Rejection::Script),
        }
    }
}

fn header_text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok().map(str::trim)
}

fn check_header_name(errors: &mut FieldErrors, field: &str, name: &str) {
    if http::HeaderName::from_bytes(name.as_bytes()).is_err() {
        errors.add(field, "must be a valid HTTP header name");
    }
}

fn check_tolerance(errors: &mut FieldErrors, field: &str, tolerance: Option<u32>) {
    if tolerance.is_some_and(|secs| !(1..=MAX_TOLERANCE_SECS).contains(&secs)) {
        errors.add(field, format!("must be 1 to {MAX_TOLERANCE_SECS} seconds"));
    }
}

/// Passes when `timestamp` (unix seconds) is within `tolerance_secs` of
/// `now`, in either direction.
fn check_fresh(timestamp: &str, now: UnixMillis, tolerance_secs: u32) -> Result<(), Rejection> {
    let sent: i64 = timestamp.parse().map_err(|_| Rejection::NoTimestamp)?;
    let now_secs = now.0.div_euclid(1000);
    if now_secs.abs_diff(sent) > u64::from(tolerance_secs) {
        return Err(Rejection::Stale);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
