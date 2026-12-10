//! The session cookie: its name, its attributes and where to find it.

use http::header::{COOKIE, HOST};
use http::{HeaderMap, HeaderValue};
use url::Url;

/// The name on https. The `__Host-` prefix makes the browser refuse the
/// cookie unless it is Secure, set for this host only and for path `/`, so a
/// sibling subdomain can't plant one.
pub const SECURE_NAME: &str = "__Host-bizkit_session";

/// The name on plain-http loopback, where a Secure cookie would not stick in
/// every browser.
pub const PLAIN_NAME: &str = "bizkit_session";

/// The email sign-in cookie's name on https.
pub const EMAIL_SECURE_NAME: &str = "__Host-bizkit_email_sign_in";

/// The email sign-in cookie's name on plain-http loopback.
pub const EMAIL_PLAIN_NAME: &str = "bizkit_email_sign_in";

/// Whether the cookie is Secure. `public_url` decides when it is set. Without
/// it, only a loopback `Host` gets a plain cookie.
#[must_use]
pub fn is_secure(public_url: Option<&Url>, headers: &HeaderMap) -> bool {
    public_url.map_or_else(
        || !headers.get(HOST).and_then(|host| host.to_str().ok()).is_some_and(is_loopback_host),
        |url| url.scheme() == "https",
    )
}

/// The cookie's name for the scheme.
#[must_use]
pub const fn name(secure: bool) -> &'static str {
    if secure { SECURE_NAME } else { PLAIN_NAME }
}

/// A `Set-Cookie` value for the session `value`, valid for `max_age_secs`.
/// `None` only if `value` isn't a legal header value, which a base64url
/// secret never is.
#[must_use]
pub fn set(secure: bool, value: &str, max_age_secs: i64) -> Option<HeaderValue> {
    set_named(name(secure), secure, value, max_age_secs)
}

/// A `Set-Cookie` value that makes the browser drop the cookie.
#[must_use]
pub fn clear(secure: bool) -> Option<HeaderValue> {
    set(secure, "", 0)
}

/// The session cookie's value in the request headers, if it has one.
#[must_use]
pub fn read(headers: &HeaderMap, secure: bool) -> Option<String> {
    read_named(headers, name(secure))
}

/// The name of the cookie that binds an emailed link to the browser that
/// asked for it. Same `__Host-` rule as the session cookie.
#[must_use]
pub const fn email_name(secure: bool) -> &'static str {
    if secure { EMAIL_SECURE_NAME } else { EMAIL_PLAIN_NAME }
}

/// A `Set-Cookie` value for the email sign-in cookie.
#[must_use]
pub fn set_email(secure: bool, value: &str, max_age_secs: i64) -> Option<HeaderValue> {
    set_named(email_name(secure), secure, value, max_age_secs)
}

/// A `Set-Cookie` value that makes the browser drop the email sign-in cookie.
#[must_use]
pub fn clear_email(secure: bool) -> Option<HeaderValue> {
    set_email(secure, "", 0)
}

/// The email sign-in cookie's value in the request headers, if it has one.
#[must_use]
pub fn read_email(headers: &HeaderMap, secure: bool) -> Option<String> {
    read_named(headers, email_name(secure))
}

fn set_named(name: &str, secure: bool, value: &str, max_age_secs: i64) -> Option<HeaderValue> {
    let secure_attr = if secure { "; Secure" } else { "" };
    let cookie = format!(
        "{name}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}{secure_attr}"
    );
    HeaderValue::from_str(&cookie).ok()
}

fn read_named(headers: &HeaderMap, wanted: &str) -> Option<String> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, value)| *name == wanted && !value.is_empty())
        .map(|(_, value)| value.to_owned())
}

fn is_loopback_host(host: &str) -> bool {
    let name = host.strip_prefix('[').map_or_else(
        || host.rsplit_once(':').map_or(host, |(name, _)| name),
        |v6| v6.split(']').next().unwrap_or(""),
    );
    name == "localhost" || name == "127.0.0.1" || name == "::1"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(*name, HeaderValue::from_str(value).unwrap());
        }
        map
    }

    #[test]
    fn public_url_decides_the_secure_flag() {
        let https: Url = "https://bizkit.example.com".parse().unwrap();
        let http: Url = "http://localhost:8080".parse().unwrap();
        assert!(is_secure(Some(&https), &HeaderMap::new()), "https");
        assert!(!is_secure(Some(&http), &HeaderMap::new()), "http");
    }

    #[test]
    fn without_a_public_url_only_loopback_is_plain() {
        for host in ["localhost:8080", "127.0.0.1:3000", "[::1]:8080", "localhost"] {
            assert!(!is_secure(None, &headers(&[("host", host)])), "{host}");
        }
        assert!(is_secure(None, &headers(&[("host", "bizkit.example.com")])), "public host");
        assert!(is_secure(None, &HeaderMap::new()), "no host");
    }

    #[test]
    fn attributes_follow_the_scheme() {
        let secure = set(true, "abc", 60).unwrap();
        assert_eq!(
            secure.to_str().unwrap(),
            "__Host-bizkit_session=abc; Path=/; HttpOnly; SameSite=Lax; Max-Age=60; Secure"
        );
        let plain = set(false, "abc", 60).unwrap();
        assert_eq!(
            plain.to_str().unwrap(),
            "bizkit_session=abc; Path=/; HttpOnly; SameSite=Lax; Max-Age=60"
        );
        assert!(clear(true).unwrap().to_str().unwrap().contains("Max-Age=0"), "clear");
    }

    #[test]
    fn the_email_cookie_has_its_own_name() {
        let secure = set_email(true, "abc", 900).unwrap();
        assert_eq!(
            secure.to_str().unwrap(),
            "__Host-bizkit_email_sign_in=abc; Path=/; HttpOnly; SameSite=Lax; Max-Age=900; Secure"
        );
        let map = headers(&[("cookie", "bizkit_session=s; bizkit_email_sign_in=e")]);
        assert_eq!(read_email(&map, false).as_deref(), Some("e"), "email cookie");
        assert_eq!(read(&map, false).as_deref(), Some("s"), "session cookie");
    }

    #[test]
    fn reads_only_its_own_cookie() {
        let map = headers(&[("cookie", "a=1; bizkit_session=tok; b=2"), ("cookie", "c=3")]);
        assert_eq!(read(&map, false).as_deref(), Some("tok"), "plain name");
        assert_eq!(read(&map, true), None, "the __Host- name is not the plain one");
        let secure = headers(&[("cookie", "bizkit_session=wrong; __Host-bizkit_session=right")]);
        assert_eq!(read(&secure, true).as_deref(), Some("right"), "secure name");
        assert_eq!(read(&headers(&[("cookie", "bizkit_session=")]), false), None, "empty value");
    }
}
