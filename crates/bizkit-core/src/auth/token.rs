//! The API token format.

use super::secret::{hash_secret, random_secret};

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

#[cfg(test)]
mod tests {
    use super::*;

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
