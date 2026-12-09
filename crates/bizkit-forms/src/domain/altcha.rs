//! An ALTCHA v1 compatible proof-of-work challenge that also carries a
//! signed issue time for the minimum fill time.
//!
//! The wire format matches <https://github.com/altcha-org/altcha>, so the MIT
//! ALTCHA widget works with `challengeurl` set to the challenge route.

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bizkit_core::time::UnixMillis;
use hmac::{KeyInit as _, Mac as _};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use utoipa::ToSchema;

use super::FormId;

type HmacSha256 = hmac::Hmac<Sha256>;

/// The proof-of-work field, the ALTCHA widget's default name.
pub(crate) const ALTCHA_FIELD: &str = "altcha";
/// The proof-of-work difficulty: the largest number a solver tries.
pub(crate) const MAX_NUMBER: u32 = 50_000;
/// How long a challenge stays valid after it is issued.
pub(crate) const CHALLENGE_TTL: Duration = Duration::from_hours(1);
const ALGORITHM: &str = "SHA-256";

/// Why a posted proof does not count. The text is stored as the
/// submission's `spam_reason`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProofError {
    /// The form asks for a challenge and none came.
    Missing,
    /// The payload doesn't decode, is for another form, or doesn't verify.
    Bad,
    /// Submitted sooner than the form's minimum fill time.
    TooFast,
    /// The challenge is past its expiry.
    Expired,
}

impl ProofError {
    pub(crate) const fn reason(self) -> &'static str {
        match self {
            Self::Missing => "missing proof",
            Self::Bad => "bad proof",
            Self::TooFast => "too fast",
            Self::Expired => "expired",
        }
    }
}

/// The per-form inputs to issuing and verifying challenges.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChallengeSettings<'a> {
    /// The form.
    pub form_id: FormId,
    /// The form's HMAC key.
    pub key: &'a str,
    /// The largest number the solver may need to try.
    pub max_number: u32,
    /// The least time between issue and submit.
    pub min_fill_ms: u32,
}

/// An ALTCHA v1 challenge.
#[expect(clippy::struct_field_names, reason = "the field names are ALTCHA's wire format")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct Challenge {
    /// Always `SHA-256`.
    pub algorithm: String,
    /// The hex SHA-256 of `salt` followed by the secret number.
    pub challenge: String,
    /// The secret number is at most this.
    pub maxnumber: u32,
    /// Random hex, then `?form=<id>&issued=<unix ms>&expires=<unix s>&`.
    pub salt: String,
    /// The hex HMAC-SHA256 of `challenge` under the form's key.
    pub signature: String,
}

/// A challenge that verified. The caller records `challenge` so it can't be
/// used twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VerifiedProof {
    /// The challenge hash.
    pub challenge: String,
    /// When the challenge stops being valid.
    pub expires_at: UnixMillis,
}

/// The payload the widget posts in [`ALTCHA_FIELD`], base64-encoded JSON.
#[derive(Debug, Deserialize)]
struct Payload {
    algorithm: String,
    challenge: String,
    number: u64,
    salt: String,
    signature: String,
}

/// Issues a challenge. `random` supplies the salt bytes and the secret
/// number, so tests can fix them; the number is taken modulo `max_number + 1`.
pub(crate) fn issue(
    settings: ChallengeSettings<'_>,
    now: UnixMillis,
    random: ([u8; 16], u32),
) -> Challenge {
    let (salt_bytes, number) = random;
    let number = number % settings.max_number.saturating_add(1);
    let expires_secs = now.plus(CHALLENGE_TTL).0 / 1000;
    let salt = format!(
        "{}?form={}&issued={}&expires={expires_secs}&",
        hex::encode(salt_bytes),
        settings.form_id,
        now.0
    );
    let challenge = solution_hash(&salt, u64::from(number));
    let signature = sign(settings.key, &challenge);
    Challenge {
        algorithm: ALGORITHM.to_owned(),
        challenge,
        maxnumber: settings.max_number,
        salt,
        signature,
    }
}

/// Verifies the posted `altcha` payload against the form and the clock.
///
/// # Errors
///
/// Why the payload doesn't count: missing, doesn't verify, came too fast or
/// expired.
pub(crate) fn verify(
    settings: ChallengeSettings<'_>,
    altcha: Option<&str>,
    now: UnixMillis,
) -> Result<VerifiedProof, ProofError> {
    let altcha = altcha.map(str::trim).filter(|v| !v.is_empty()).ok_or(ProofError::Missing)?;
    let bytes = STANDARD.decode(altcha).map_err(|_| ProofError::Bad)?;
    let payload: Payload = serde_json::from_slice(&bytes).map_err(|_| ProofError::Bad)?;
    if payload.algorithm != ALGORITHM || payload.number > u64::from(settings.max_number) {
        return Err(ProofError::Bad);
    }
    let params = SaltParams::parse(&payload.salt).ok_or(ProofError::Bad)?;
    if params.form_id != settings.form_id {
        return Err(ProofError::Bad);
    }
    let signature = hex::decode(&payload.signature).map_err(|_| ProofError::Bad)?;
    let mut mac =
        HmacSha256::new_from_slice(settings.key.as_bytes()).map_err(|_| ProofError::Bad)?;
    mac.update(payload.challenge.as_bytes());
    mac.verify_slice(&signature).map_err(|_| ProofError::Bad)?;
    if solution_hash(&payload.salt, payload.number) != payload.challenge {
        return Err(ProofError::Bad);
    }
    if now.0 < params.issued.0.saturating_add(i64::from(settings.min_fill_ms)) {
        return Err(ProofError::TooFast);
    }
    let expires_at = UnixMillis(params.expires_secs.saturating_mul(1000));
    let ttl_ms = i64::try_from(CHALLENGE_TTL.as_millis()).unwrap_or(i64::MAX);
    if expires_at.0 > params.issued.0.saturating_add(ttl_ms) {
        return Err(ProofError::Bad);
    }
    if now > expires_at {
        return Err(ProofError::Expired);
    }
    Ok(VerifiedProof { challenge: payload.challenge, expires_at })
}

#[derive(Debug)]
struct SaltParams {
    form_id: FormId,
    issued: UnixMillis,
    expires_secs: i64,
}

impl SaltParams {
    /// Only the issued shape parses. The hash input is the salt followed by
    /// the number, so without the trailing `&` a client could move leading
    /// digits of the number onto `expires` and keep the same signed hash.
    fn parse(salt: &str) -> Option<Self> {
        let (_, query) = salt.strip_suffix('&')?.split_once('?')?;
        let (mut form_id, mut issued, mut expires_secs) = (None, None, None);
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            match &*key {
                "form" => form_id = value.parse().ok(),
                "issued" => issued = value.parse().ok().map(UnixMillis),
                "expires" => expires_secs = value.parse().ok(),
                _ => {}
            }
        }
        Some(Self { form_id: form_id?, issued: issued?, expires_secs: expires_secs? })
    }
}

fn solution_hash(salt: &str, number: u64) -> String {
    hex::encode(Sha256::digest(format!("{salt}{number}").as_bytes()))
}

fn sign(key: &str, challenge: &str) -> String {
    // HMAC accepts keys of any length, so this can't fail.
    let mac = HmacSha256::new_from_slice(key.as_bytes()).map(|mut mac| {
        mac.update(challenge.as_bytes());
        mac.finalize().into_bytes()
    });
    mac.map_or_else(|_| String::new(), hex::encode)
}

/// Solves `challenge` the way the widget does and encodes the payload.
#[cfg(test)]
pub(crate) fn solve(challenge: &Challenge) -> String {
    let number = (0..=u64::from(challenge.maxnumber))
        .find(|n| solution_hash(&challenge.salt, *n) == challenge.challenge)
        .unwrap();
    let payload = serde_json::json!({
        "algorithm": challenge.algorithm,
        "challenge": challenge.challenge,
        "number": number,
        "salt": challenge.salt,
        "signature": challenge.signature,
        "took": 12,
    });
    STANDARD.encode(payload.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "test-key";
    const NOW: UnixMillis = UnixMillis(1_800_000_000_000);

    fn settings() -> ChallengeSettings<'static> {
        ChallengeSettings {
            form_id: "0190a5d0-0000-7000-8000-000000000001".parse().unwrap(),
            key: KEY,
            max_number: 1000,
            min_fill_ms: 3000,
        }
    }

    fn issued() -> Challenge {
        issue(settings(), NOW, ([7; 16], 4242))
    }

    #[test]
    fn a_solved_challenge_verifies_after_the_fill_time() {
        let challenge = issued();
        assert_eq!(challenge.maxnumber, 1000, "max number");
        let proof = verify(settings(), Some(&solve(&challenge)), NOW.plus(Duration::from_secs(5)));
        assert_eq!(
            proof,
            Ok(VerifiedProof {
                challenge: challenge.challenge,
                expires_at: UnixMillis((NOW.0 / 1000 + 3600) * 1000),
            }),
            "verified"
        );
    }

    #[test]
    fn rejections() {
        let challenge = issued();
        let good = solve(&challenge);
        let later = NOW.plus(Duration::from_secs(5));
        assert_eq!(verify(settings(), None, later), Err(ProofError::Missing), "missing");
        assert_eq!(verify(settings(), Some(" "), later), Err(ProofError::Missing), "blank");
        assert_eq!(verify(settings(), Some("%%%"), later), Err(ProofError::Bad), "not base64");
        assert_eq!(verify(settings(), Some(&good), NOW), Err(ProofError::TooFast), "too fast");
        assert_eq!(
            verify(settings(), Some(&good), NOW.plus(Duration::from_hours(2))),
            Err(ProofError::Expired),
            "expired"
        );
        let other_key = ChallengeSettings { key: "other", ..settings() };
        assert_eq!(verify(other_key, Some(&good), later), Err(ProofError::Bad), "other key");
        let other_form = ChallengeSettings {
            form_id: "0190a5d0-0000-7000-8000-000000000002".parse().unwrap(),
            ..settings()
        };
        assert_eq!(verify(other_form, Some(&good), later), Err(ProofError::Bad), "other form");
    }

    /// The hash covers `salt + number`, so digits can move between them. The
    /// trailing `&` stops that from stretching `expires`.
    #[test]
    fn digits_moved_onto_the_salt_fail() {
        let challenge = issued();
        let number = (0..=1000u64)
            .find(|n| solution_hash(&challenge.salt, *n) == challenge.challenge)
            .unwrap();
        let digits = number.to_string();
        let (first, rest) = digits.split_at(1);
        let forged_salt = format!("{}{first}", challenge.salt);
        assert_eq!(
            solution_hash(&forged_salt, rest.parse().unwrap()),
            challenge.challenge,
            "same hash"
        );
        let payload = serde_json::json!({
            "algorithm": challenge.algorithm,
            "challenge": challenge.challenge,
            "number": rest.parse::<u64>().unwrap(),
            "salt": forged_salt,
            "signature": challenge.signature,
        });
        let later = NOW.plus(Duration::from_secs(5));
        assert_eq!(
            verify(settings(), Some(&STANDARD.encode(payload.to_string())), later),
            Err(ProofError::Bad),
            "forged salt"
        );
    }

    #[test]
    fn a_wrong_number_fails() {
        let challenge = issued();
        let payload = serde_json::json!({
            "algorithm": challenge.algorithm,
            "challenge": challenge.challenge,
            "number": 1001,
            "salt": challenge.salt,
            "signature": challenge.signature,
        });
        let later = NOW.plus(Duration::from_secs(5));
        assert_eq!(
            verify(settings(), Some(&STANDARD.encode(payload.to_string())), later),
            Err(ProofError::Bad),
            "number above max"
        );
    }

    /// Arbitrary payloads never panic and never verify.
    #[test]
    fn fuzz_verify() {
        bolero::check!().with_type::<(bool, Vec<u8>)>().for_each(|(encode, bytes)| {
            let altcha = if *encode {
                STANDARD.encode(bytes)
            } else {
                String::from_utf8_lossy(bytes).into_owned()
            };
            let result = verify(settings(), Some(&altcha), NOW.plus(Duration::from_secs(5)));
            assert!(result.is_err(), "a random payload verified");
        });
    }
}
