//! Checking a delivery against a verifier.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit as _, Mac as _};
use http::HeaderMap;
use sha2::Sha256;

use super::verifier::{Algorithm, HmacBody, SignatureEncoding, Verifier};

/// Why a delivery failed verification. It goes to the log, never to the
/// sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rejection {
    /// The signature header is missing, has the wrong prefix or doesn't decode.
    NoSignature,
    /// No listed secret produced the signature, or none of them opened.
    NoMatch,
}

impl Verifier {
    /// True when [`Verifier::verify`] reads secrets.
    pub(crate) const fn needs_secrets(&self) -> bool {
        match self {
            Self::None => false,
            Self::HmacBody(_) => true,
        }
    }

    /// Checks the delivery's raw headers and raw body. `secrets` are the
    /// project's opened secret values by name. Returns what vouched for the
    /// delivery, for the event's `verified_by`.
    ///
    /// # Errors
    ///
    /// The reason the delivery failed.
    pub(crate) fn verify(
        &self,
        headers: &HeaderMap,
        body: &[u8],
        secrets: &BTreeMap<&str, &str>,
    ) -> Result<String, Rejection> {
        match self {
            Self::None => Ok("none".to_owned()),
            Self::HmacBody(config) => verify_hmac_body(config, headers, body, secrets),
        }
    }
}

fn verify_hmac_body(
    config: &HmacBody,
    headers: &HeaderMap,
    body: &[u8],
    secrets: &BTreeMap<&str, &str>,
) -> Result<String, Rejection> {
    let signature = signature_bytes(config, headers).ok_or(Rejection::NoSignature)?;
    // A secret that is missing or didn't open counts as no match, so the
    // other listed secrets still work during a rotation.
    for name in &config.secrets {
        let Some(secret) = secrets.get(name.as_str()) else { continue };
        let matches = match config.algorithm {
            Algorithm::Sha256 => {
                Hmac::<Sha256>::new_from_slice(secret.as_bytes()).is_ok_and(|mut mac| {
                    mac.update(body);
                    mac.verify_slice(&signature).is_ok()
                })
            }
        };
        if matches {
            return Ok(format!("hmac_body:{name}"));
        }
    }
    Err(Rejection::NoMatch)
}

fn signature_bytes(config: &HmacBody, headers: &HeaderMap) -> Option<Vec<u8>> {
    let value = headers.get(config.header.as_str())?.to_str().ok()?.trim();
    let encoded = value.strip_prefix(config.prefix.as_str())?;
    match config.encoding {
        SignatureEncoding::Hex => hex::decode(encoded).ok(),
        SignatureEncoding::Base64 => STANDARD.decode(encoded).ok(),
    }
}

#[cfg(test)]
mod tests {
    use http::HeaderValue;

    use super::*;
    use crate::domain::VerifierInput;

    /// The example in GitHub's "Validating webhook deliveries" page.
    const GITHUB_SECRET: &str = "It's a Secret to Everybody";
    const GITHUB_BODY: &[u8] = b"Hello, World!";
    const GITHUB_SIGNATURE: &str =
        "sha256=757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17";

    fn github(secret_names: &[&str]) -> Verifier {
        let input = serde_json::json!({ "preset": "github", "secrets": secret_names });
        serde_json::from_value::<VerifierInput>(input).unwrap().expand().verifier
    }

    fn secrets<'a>(pairs: &[(&'a str, &'a str)]) -> BTreeMap<&'a str, &'a str> {
        pairs.iter().copied().collect()
    }

    fn signed(signature: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("x-hub-signature-256", HeaderValue::from_str(signature).unwrap());
        headers
    }

    #[test]
    fn the_github_documentation_example_verifies() {
        let verified = github(&["GH"]).verify(
            &signed(GITHUB_SIGNATURE),
            GITHUB_BODY,
            &secrets(&[("GH", GITHUB_SECRET)]),
        );
        assert_eq!(verified, Ok("hmac_body:GH".to_owned()), "documented signature");
    }

    #[test]
    fn a_changed_body_or_signature_or_secret_fails() {
        let good = secrets(&[("GH", GITHUB_SECRET)]);
        let verifier = github(&["GH"]);
        let headers = signed(GITHUB_SIGNATURE);
        assert_eq!(verifier.verify(&headers, b"Hello, World?", &good), Err(Rejection::NoMatch));
        assert_eq!(
            verifier.verify(&headers, GITHUB_BODY, &secrets(&[("GH", "another")])),
            Err(Rejection::NoMatch),
            "another secret"
        );
        let flipped = GITHUB_SIGNATURE.replace("757107", "757108");
        assert_eq!(
            verifier.verify(&signed(&flipped), GITHUB_BODY, &good),
            Err(Rejection::NoMatch),
            "one changed digit"
        );
    }

    #[test]
    fn a_missing_wrong_or_undecodable_signature_header_fails() {
        let good = secrets(&[("GH", GITHUB_SECRET)]);
        let verifier = github(&["GH"]);
        let no_prefix = GITHUB_SIGNATURE.trim_start_matches("sha256=");
        for headers in [HeaderMap::new(), signed(no_prefix), signed("sha256=zz"), signed("")] {
            assert_eq!(
                verifier.verify(&headers, GITHUB_BODY, &good),
                Err(Rejection::NoSignature),
                "{headers:?}"
            );
        }
    }

    #[test]
    fn any_listed_secret_may_match_and_a_missing_one_is_skipped() {
        let verifier = github(&["OLD", "GONE", "NEW"]);
        let opened = secrets(&[("OLD", "retired"), ("NEW", GITHUB_SECRET)]);
        assert_eq!(
            verifier.verify(&signed(GITHUB_SIGNATURE), GITHUB_BODY, &opened),
            Ok("hmac_body:NEW".to_owned()),
            "the second opened secret matches"
        );
        assert_eq!(
            verifier.verify(&signed(GITHUB_SIGNATURE), GITHUB_BODY, &BTreeMap::new()),
            Err(Rejection::NoMatch),
            "nothing opened"
        );
    }

    #[test]
    fn base64_signatures_without_a_prefix_verify() {
        let verifier: VerifierInput = serde_json::from_value(serde_json::json!({
            "kind": "hmac_body", "header": "X-Sig", "algorithm": "sha256",
            "encoding": "base64", "secrets": ["K"],
        }))
        .unwrap();
        let mut mac = Hmac::<Sha256>::new_from_slice(b"key").unwrap();
        mac.update(b"body");
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-sig",
            HeaderValue::from_str(&STANDARD.encode(mac.finalize().into_bytes())).unwrap(),
        );
        assert_eq!(
            verifier.expand().verifier.verify(&headers, b"body", &secrets(&[("K", "key")])),
            Ok("hmac_body:K".to_owned()),
            "base64"
        );
    }

    #[test]
    fn none_accepts_everything_without_secrets() {
        assert!(!Verifier::None.needs_secrets(), "no secrets");
        assert_eq!(
            Verifier::None.verify(&HeaderMap::new(), b"", &BTreeMap::new()),
            Ok("none".to_owned()),
            "accepted"
        );
    }
}
