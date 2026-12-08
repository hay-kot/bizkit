//! The API token format and its expiry choices.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::secret::{hash_secret, random_secret};
use crate::time::UnixMillis;

/// What every API token secret starts with, so leaked ones are easy to spot.
pub const API_TOKEN_PREFIX: &str = "bk_";

/// How many leading characters of a secret the UI may show.
const DISPLAY_PREFIX_LEN: usize = 10;

/// A freshly made API token: the secret to show once, and what to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewToken {
    /// The full secret. Shown once, never stored.
    pub secret: String,
    /// The SHA-256 hex of the secret, the only form the database keeps.
    pub secret_hash: String,
    /// The first 10 characters of the secret, for telling tokens apart.
    pub display_prefix: String,
}

impl NewToken {
    /// `bk_` and 32 random bytes in base64url.
    #[must_use]
    pub fn generate() -> Self {
        Self::from_secret(format!("{API_TOKEN_PREFIX}{}", random_secret()))
    }

    /// The stored forms of an existing `secret`.
    #[must_use]
    pub fn from_secret(secret: String) -> Self {
        let secret_hash = hash_secret(&secret);
        let display_prefix = secret.chars().take(DISPLAY_PREFIX_LEN).collect();
        Self { secret, secret_hash, display_prefix }
    }
}

/// How long a new token works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub enum TokenExpiry {
    /// One day.
    #[serde(rename = "1d")]
    Day,
    /// Seven days.
    #[serde(rename = "7d")]
    Week,
    /// Thirty days.
    #[serde(rename = "30d")]
    Month,
    /// Ninety days.
    #[serde(rename = "90d")]
    Quarter,
    /// One year.
    #[serde(rename = "365d")]
    Year,
    /// No expiry.
    #[serde(rename = "never")]
    Never,
}

impl TokenExpiry {
    /// When a token made at `now` expires, or `None` for a token that never does.
    #[must_use]
    pub fn expires_at(self, now: UnixMillis) -> Option<UnixMillis> {
        let days: u64 = match self {
            Self::Day => 1,
            Self::Week => 7,
            Self::Month => 30,
            Self::Quarter => 90,
            Self::Year => 365,
            Self::Never => return None,
        };
        Some(now.plus(Duration::from_secs(days * 24 * 60 * 60)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expiry_choices_round_trip_and_add_days() {
        for (text, expiry, days) in [
            ("1d", TokenExpiry::Day, Some(1)),
            ("7d", TokenExpiry::Week, Some(7)),
            ("30d", TokenExpiry::Month, Some(30)),
            ("90d", TokenExpiry::Quarter, Some(90)),
            ("365d", TokenExpiry::Year, Some(365)),
            ("never", TokenExpiry::Never, None),
        ] {
            let parsed: TokenExpiry = serde_json::from_str(&format!("\"{text}\"")).unwrap();
            assert_eq!(parsed, expiry, "{text}");
            assert_eq!(serde_json::to_string(&expiry).unwrap(), format!("\"{text}\""), "{text}");
            let at = expiry.expires_at(UnixMillis(1_000));
            assert_eq!(at, days.map(|d| UnixMillis(1_000 + d * 86_400_000)), "{text} expiry");
        }
        assert!(serde_json::from_str::<TokenExpiry>("\"2d\"").is_err(), "unlisted choice");
    }

    #[test]
    fn tokens_have_the_prefix_and_keep_a_short_display_prefix() {
        let token = NewToken::generate();
        assert!(token.secret.starts_with("bk_"), "prefix");
        assert_eq!(token.secret.len(), 3 + 43, "prefix and 32 bytes");
        assert_eq!(
            token.secret.get(..10),
            Some(token.display_prefix.as_str()),
            "first 10 characters"
        );
        assert_eq!(token.secret_hash, hash_secret(&token.secret), "hash of the secret");
        assert!(!token.secret_hash.contains(&token.secret), "never the secret");
    }
}
