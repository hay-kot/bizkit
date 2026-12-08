//! Random secrets and the hashes the database keeps of them.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngExt as _;
use sha2::{Digest as _, Sha256};

/// 32 random bytes as unpadded base64url: 43 characters.
#[must_use]
pub fn random_secret() -> String {
    let bytes: [u8; 32] = rand::rng().random();
    URL_SAFE_NO_PAD.encode(bytes)
}

/// The SHA-256 of `secret` in lowercase hex.
///
/// A fast unkeyed hash is enough because every secret is 256 random bits:
/// there is nothing to guess offline, and the database never holds a usable
/// secret.
#[must_use]
pub fn hash_secret(secret: &str) -> String {
    Sha256::digest(secret.as_bytes())
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 0x0f])
        .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_43_url_safe_chars() {
        let secret = random_secret();
        assert_eq!(secret.len(), 43, "32 bytes in unpadded base64");
        assert!(
            secret.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            "url safe"
        );
        assert_ne!(secret, random_secret(), "random");
    }

    #[test]
    fn hashes_are_hex_sha256() {
        assert_eq!(
            hash_secret("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "known vector"
        );
    }
}
