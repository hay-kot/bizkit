//! The cross-origin guard: a browser carries cookies on any request, so a
//! write the page of another site triggers must be refused. Ported from ktrlr
//! cloud's `cross_origin_guard`.

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::{IntoResponse as _, Response};
use http::{HeaderMap, Method, header};

use crate::error::ApiError;

/// Refuses a cross-site write made with the browser's cookies, as Go's
/// `http.CrossOriginProtection` does: `Sec-Fetch-Site` decides when the
/// browser sends it, else `Origin` must name this host.
///
/// Reads pass. So does a request with an `Authorization` header: a
/// cross-site page can't set that header without a CORS preflight, which
/// this server never grants, so the header is its own proof. A request with
/// neither `Sec-Fetch-Site` nor `Origin` comes from no browser.
pub(crate) async fn cross_origin_guard(request: Request, next: Next) -> Response {
    if allows(request.method(), request.headers()) {
        next.run(request).await
    } else {
        ApiError::Forbidden("cross-origin request refused".to_owned()).into_response()
    }
}

fn allows(method: &Method, headers: &HeaderMap) -> bool {
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
        || headers.contains_key(header::AUTHORIZATION)
    {
        return true;
    }
    if let Some(site) = headers.get("sec-fetch-site") {
        return matches!(site.to_str().unwrap_or(""), "same-origin" | "none");
    }
    let Some(origin) = headers.get(header::ORIGIN) else { return true };
    let origin_host = origin.to_str().unwrap_or("").split_once("://").map(|(_, rest)| rest);
    origin_host.is_some() && origin_host == headers.get(header::HOST).and_then(|h| h.to_str().ok())
}

#[cfg(test)]
mod tests {
    use http::HeaderValue;

    use super::*;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(*name, HeaderValue::from_str(value).unwrap());
        }
        map
    }

    #[test]
    fn reads_always_pass() {
        let cross = headers(&[("sec-fetch-site", "cross-site")]);
        for method in [Method::GET, Method::HEAD, Method::OPTIONS] {
            assert!(allows(&method, &cross), "{method}");
        }
    }

    #[test]
    fn writes_follow_sec_fetch_site_first() {
        for (site, ok) in
            [("same-origin", true), ("none", true), ("same-site", false), ("cross-site", false)]
        {
            assert_eq!(allows(&Method::POST, &headers(&[("sec-fetch-site", site)])), ok, "{site}");
        }
        let lying_origin = headers(&[
            ("sec-fetch-site", "cross-site"),
            ("origin", "http://a.test"),
            ("host", "a.test"),
        ]);
        assert!(
            !allows(&Method::POST, &lying_origin),
            "Sec-Fetch-Site wins over a matching Origin"
        );
    }

    #[test]
    fn without_sec_fetch_site_origin_must_name_the_host() {
        let same = headers(&[("origin", "https://a.test"), ("host", "a.test")]);
        assert!(allows(&Method::DELETE, &same), "same origin");
        let other = headers(&[("origin", "https://evil.test"), ("host", "a.test")]);
        assert!(!allows(&Method::DELETE, &other), "other origin");
        let null = headers(&[("origin", "null"), ("host", "a.test")]);
        assert!(!allows(&Method::POST, &null), "opaque origin");
        assert!(allows(&Method::POST, &HeaderMap::new()), "no browser headers: not a browser");
    }

    #[test]
    fn an_authorization_header_skips_the_check() {
        let bearer = headers(&[("authorization", "Bearer x"), ("sec-fetch-site", "cross-site")]);
        assert!(allows(&Method::POST, &bearer), "bearer");
    }
}
