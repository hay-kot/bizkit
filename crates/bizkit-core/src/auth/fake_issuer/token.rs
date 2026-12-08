//! ID tokens signed by the fake issuer.

use anyhow::{Context as _, anyhow};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use openidconnect::PrivateSigningKey as _;
use openidconnect::core::CoreJwsSigningAlgorithm;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::{FakeIssuer, PendingCode};

const LIFETIME_SECS: i64 = 3600;

/// Domains with no `hd` claim, as for Google's consumer accounts.
const CONSUMER_DOMAINS: [&str; 2] = ["gmail.com", "googlemail.com"];

/// The `sub` the fake issuer gives `email`: stable, so a user seeded with it
/// is the same user when they sign in later.
#[must_use]
pub fn subject_for(email: &str) -> String {
    let digest = Sha256::digest(email.as_bytes());
    digest.iter().take(10).fold(String::new(), |mut acc, byte| {
        acc.push_str(&byte.to_string());
        acc
    })
}

/// The claims for `pending`. A stable `sub` per email, `email_verified` true,
/// and `hd` set to the email domain unless the account is a consumer one.
fn claims(fake: &FakeIssuer, pending: &PendingCode, nonce: &str, now: i64) -> Value {
    let domain = pending.email.rsplit_once('@').map_or("", |(_, domain)| domain);
    let sub = subject_for(&pending.email);
    let local = pending.email.split('@').next().unwrap_or_default();
    let mut claims = json!({
        "iss": fake.inner.issuer,
        "aud": pending.client_id,
        "sub": sub,
        "iat": now,
        "exp": now + LIFETIME_SECS,
        "nonce": nonce,
        "email": pending.email,
        "email_verified": true,
        "name": local,
        "picture": format!("https://avatars.example.test/{sub}.png"),
    });
    if !CONSUMER_DOMAINS.contains(&domain)
        && let Some(map) = claims.as_object_mut()
    {
        map.insert("hd".to_owned(), Value::String(domain.to_owned()));
    }
    claims
}

/// A signed RS256 ID token for `pending`. `wrong_nonce` swaps the nonce for
/// one the sign-in never sent.
pub(super) fn id_token(
    fake: &FakeIssuer,
    pending: &PendingCode,
    wrong_nonce: bool,
) -> anyhow::Result<String> {
    let (key, kid) = fake.active_key().ok_or_else(|| anyhow!("the fake issuer has no key"))?;
    let nonce = if wrong_nonce { "tampered-nonce" } else { pending.nonce.as_str() };
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let header = json!({ "alg": "RS256", "typ": "JWT", "kid": kid });
    let payload = claims(fake, pending, nonce, now);
    let signing_input = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(&header).context("encoding the header")?),
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(&payload).context("encoding the claims")?),
    );
    let signature = key
        .sign(&CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256, signing_input.as_bytes())
        .map_err(|err| anyhow!("signing: {err}"))?;
    Ok(format!("{signing_input}.{}", URL_SAFE_NO_PAD.encode(signature)))
}
