//! Where to send the browser after sign-in.

/// The longest `next` path kept. Longer ones fall back to `/`.
const MAX_LEN: usize = 2048;

/// A safe post-sign-in destination: a relative path that starts with a
/// single `/`. Anything else gives `/`, so a crafted link can't bounce a
/// signed-in browser to another site.
///
/// Browsers read `\` as `/` and drop tabs and newlines inside a URL, so
/// `/\evil.test` and `/<TAB>/evil.test` both reach another host. The check
/// keeps only visible ASCII without a backslash. That also keeps the value
/// legal in a `Location` header.
#[must_use]
pub fn sanitize_next(raw: Option<&str>) -> String {
    let Some(next) = raw else { return "/".to_owned() };
    let relative = next.starts_with('/') && !next.starts_with("//");
    let clean = next.len() <= MAX_LEN && next.bytes().all(|b| b.is_ascii_graphic() && b != b'\\');
    if relative && clean { next.to_owned() } else { "/".to_owned() }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn keeps_relative_paths() {
        for ok in ["/", "/w/abc", "/w/abc?tab=2#top", "/invite/x_y-z"] {
            assert_eq!(sanitize_next(Some(ok)), ok, "{ok}");
        }
    }

    #[test]
    fn everything_else_goes_home() {
        for bad in [
            "",
            "w/abc",
            "//evil.test",
            "///evil.test",
            "https://evil.test",
            "http:/evil.test",
            "javascript:alert(1)",
            "/\\evil.test",
            "/\t/evil.test",
            "/\n/evil.test",
            "/ok\r\nSet-Cookie: x=1",
            "/with space",
            "/na\u{ef}ve",
        ] {
            assert_eq!(sanitize_next(Some(bad)), "/", "{bad:?}");
        }
        assert_eq!(sanitize_next(None), "/", "missing");
        assert_eq!(sanitize_next(Some(&format!("/{}", "a".repeat(3000)))), "/", "too long");
    }

    proptest! {
        #[test]
        fn the_result_is_always_a_same_origin_path(raw in ".*") {
            let next = sanitize_next(Some(&raw));
            prop_assert!(next.starts_with('/'));
            prop_assert!(!next.starts_with("//"));
            prop_assert!(!next.contains('\\'));
            prop_assert!(next.bytes().all(|b| b.is_ascii_graphic()));
        }
    }
}
