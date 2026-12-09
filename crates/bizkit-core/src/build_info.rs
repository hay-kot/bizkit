//! What the running binary was built from.
//!
//! The release build sets `BUILD_VERSION`, `BUILD_COMMIT` and `BUILD_DATE` in
//! the environment of `cargo`. A plain `cargo build` leaves them out, and the
//! version falls back to the crate version.

/// The release version, such as `1.4.0`, or the crate version for a local build.
pub const VERSION: &str = or_default(option_env!("BUILD_VERSION"), env!("CARGO_PKG_VERSION"));

/// The git commit the binary was built from, or `unknown`.
pub const COMMIT: &str = or_default(option_env!("BUILD_COMMIT"), "unknown");

/// When the binary was built, as an RFC 3339 time, or `unknown`.
pub const DATE: &str = or_default(option_env!("BUILD_DATE"), "unknown");

/// An empty variable counts as unset: a Docker build passes all three
/// variables through, empty when the caller gave no value.
const fn or_default(value: Option<&'static str>, default: &'static str) -> &'static str {
    match value {
        Some(value) if !value.is_empty() => value,
        _ => default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_value_gives_the_default() {
        assert_eq!(or_default(Some(""), "fallback"), "fallback", "empty");
        assert_eq!(or_default(None, "fallback"), "fallback", "unset");
        assert_eq!(or_default(Some("1.2.3"), "fallback"), "1.2.3", "set");
    }
}
