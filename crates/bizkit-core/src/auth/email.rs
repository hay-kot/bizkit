//! Email sign-in values: address checks and the one-time key.

use rand::RngExt as _;

use super::secret::random_secret;

/// The longest email address, in bytes, that start accepts.
pub const MAX_EMAIL: usize = 254;

/// Crockford base32: no `I`, `L`, `O` or `U`, so a typed code has fewer
/// look-alike mistakes.
const CODE_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE_LEN: usize = 8;

/// Trims and lowercases an email, the form the database stores. Dots and `+`
/// stay, so two spellings that one mailbox accepts are two accounts.
#[must_use]
pub fn normalize_email(raw: &str) -> String {
    raw.trim().to_lowercase()
}

/// A cheap shape check: one `@`, text on both sides, a dot in the domain, no
/// whitespace, at most [`MAX_EMAIL`] bytes. Delivery is the real check.
#[must_use]
pub fn is_plausible_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else { return false };
    email.len() <= MAX_EMAIL
        && !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains('@')
        && !email.chars().any(char::is_whitespace)
}

/// The one-time key in a sign-in mail: a link token and a short code for
/// typing on another device. The database keeps only hashes of both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailKey {
    /// 32 random bytes as unpadded base64url, for the link.
    pub token: String,
    /// 8 characters of Crockford base32 (40 bits).
    pub code: String,
}

impl EmailKey {
    /// A fresh random key.
    #[must_use]
    pub fn generate() -> Self {
        let mut rng = rand::rng();
        let code = (0..CODE_LEN)
            .filter_map(|_| {
                let index = rng.random_range(0..CODE_ALPHABET.len());
                CODE_ALPHABET.get(index).map(|&byte| char::from(byte))
            })
            .collect();
        Self { token: random_secret(), code }
    }
}

impl EmailKey {
    /// The code as the mail shows it: `XXXX-XXXX`.
    #[must_use]
    pub fn display_code(&self) -> String {
        let head: String = self.code.chars().take(CODE_LEN / 2).collect();
        let tail: String = self.code.chars().skip(CODE_LEN / 2).collect();
        format!("{head}-{tail}")
    }
}

/// The form of a typed code that matches the stored one: uppercase, no
/// spaces or dashes, and `I` and `L` read as `1`, `O` as `0`.
#[must_use]
pub fn normalize_code(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .flat_map(char::to_uppercase)
        .map(|c| match c {
            'I' | 'L' => '1',
            'O' => '0',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_trims_and_lowercases_only() {
        assert_eq!(normalize_email("  A.B+c@Example.COM "), "a.b+c@example.com", "normalized");
    }

    #[test]
    fn plausible_emails() {
        assert!(is_plausible_email("a@example.com"), "plain");
        for bad in ["a", "@example.com", "a@example", "a@@example.com", "a b@example.com", "a@.com"]
        {
            assert!(!is_plausible_email(bad), "{bad} should be rejected");
        }
        let long = format!("{}@example.com", "a".repeat(MAX_EMAIL));
        assert!(!is_plausible_email(&long), "too long");
        let limit = format!("{}@example.com", "a".repeat(MAX_EMAIL - "@example.com".len()));
        assert_eq!(limit.len(), MAX_EMAIL, "limit length");
        assert!(is_plausible_email(&limit), "exactly at the limit");
    }

    #[test]
    fn keys_have_the_documented_shape() {
        let key = EmailKey::generate();
        assert_eq!(key.token.len(), 43, "32 bytes in unpadded base64");
        assert_eq!(key.code.len(), CODE_LEN, "code length");
        assert!(key.code.bytes().all(|b| CODE_ALPHABET.contains(&b)), "alphabet: {}", key.code);
        assert_ne!(key, EmailKey::generate(), "random");
    }

    #[test]
    fn generated_codes_survive_normalization() {
        for _ in 0..50 {
            let key = EmailKey::generate();
            assert_eq!(normalize_code(&key.code), key.code, "code {}", key.code);
        }
    }

    #[test]
    fn typed_codes_are_forgiven() {
        assert_eq!(normalize_code(" ab3d-ef9g "), "AB3DEF9G", "case, space, dash");
        assert_eq!(normalize_code("iLoO"), "1100", "similar letters");
        assert_eq!(normalize_code("abcd efgh"), "ABCDEFGH", "inner space");
    }
}
