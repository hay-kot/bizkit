//! Answers to a submitter. JSON clients get JSON; browser form posts get a
//! redirect or a small HTML page. Those pages share the app's origin, so
//! every echoed value is escaped and the responses forbid everything.

use std::fmt::Write as _;

use axum::Json;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse as _, Response};
use bizkit_core::ApiError;
use serde::Serialize;
use url::Url;
use utoipa::ToSchema;

const CSP: &str = "default-src 'none'";

/// A submission was taken.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct SubmissionAccepted {
    /// Always true.
    pub ok: bool,
}

/// How the caller wants its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reply {
    Json,
    Html,
}

impl Reply {
    /// JSON when the body is JSON or `Accept` names JSON.
    pub(crate) fn of(headers: &HeaderMap) -> Self {
        let text = |name| headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("");
        let json = |value: &str| value.to_ascii_lowercase().contains("application/json");
        if json(text(header::CONTENT_TYPE)) || json(text(header::ACCEPT)) {
            Self::Json
        } else {
            Self::Html
        }
    }

    /// The answer to a taken submission, spam included.
    pub(crate) fn accepted(self, redirect_url: Option<&str>) -> Response {
        match self {
            Self::Json => {
                (StatusCode::CREATED, Json(SubmissionAccepted { ok: true })).into_response()
            }
            Self::Html => redirect_url.and_then(|url| HeaderValue::from_str(url).ok()).map_or_else(
                || html(StatusCode::OK, "Thanks!", "<p>Your submission was received.</p>"),
                |location| {
                    let mut response = StatusCode::SEE_OTHER.into_response();
                    response.headers_mut().insert(header::LOCATION, location);
                    response
                },
            ),
        }
    }

    /// The answer to a refused submission.
    pub(crate) fn error(self, err: ApiError, headers: &HeaderMap) -> Response {
        match self {
            Self::Json => err.into_response(),
            Self::Html => {
                let message = if matches!(err, ApiError::Internal(_)) {
                    "Something went wrong on our side.".to_owned()
                } else {
                    err.to_string()
                };
                let mut body = format!("<p>{}</p>", escape(&message));
                body.push_str(&back_link(headers));
                html(err.code().status(), "Your submission didn't go through", &body)
            }
        }
    }
}

/// A link back to the sending page, when it is an http(s) URL.
fn back_link(headers: &HeaderMap) -> String {
    headers
        .get(header::REFERER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| Url::parse(v).ok())
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .map_or_else(
            || "<p>Go back and try again.</p>".to_owned(),
            |url| format!("<p><a href=\"{}\">Go back and try again</a></p>", escape(url.as_str())),
        )
}

fn html(status: StatusCode, title: &str, body: &str) -> Response {
    let mut page = String::from(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
    );
    let _written = write!(
        page,
        "<title>{title}</title></head><body><h1>{title}</h1>{body}</body></html>",
        title = escape(title)
    );
    let mut response = (status, page).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

/// HTML-escapes text for element content and quoted attributes.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping_covers_markup_and_quotes() {
        assert_eq!(escape("<a href=\"x\">&'"), "&lt;a href=&quot;x&quot;&gt;&amp;&#39;");
    }

    #[test]
    fn json_is_chosen_by_body_or_accept() {
        let mut headers = HeaderMap::new();
        assert_eq!(Reply::of(&headers), Reply::Html, "bare");
        headers.insert(header::ACCEPT, HeaderValue::from_static("application/json"));
        assert_eq!(Reply::of(&headers), Reply::Json, "accept");
        let mut posted = HeaderMap::new();
        posted.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
        assert_eq!(Reply::of(&posted), Reply::Json, "content type");
    }
}
