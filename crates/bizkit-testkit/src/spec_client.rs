//! An HTTP client that fails the test when a response strays from the
//! app's own OpenAPI document.

#![expect(clippy::panic, reason = "a response that strays from the spec fails the test")]

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use axum_test::TestServer;
use http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// Checks responses against the OpenAPI document. Request bodies are not
/// checked, so negative tests can send bad input.
pub struct SpecChecker {
    spec: Value,
    validators: Mutex<HashMap<String, Arc<jsonschema::Validator>>>,
}

impl fmt::Debug for SpecChecker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SpecChecker").finish_non_exhaustive()
    }
}

impl SpecChecker {
    /// A checker for `spec`, the app's OpenAPI document as JSON.
    #[must_use]
    pub fn new(spec: Value) -> Self {
        Self { spec, validators: Mutex::new(HashMap::new()) }
    }

    /// The documented template for `path`, preferring static segments.
    fn template(&self, path: &str) -> Option<&str> {
        let paths = self.spec.get("paths")?.as_object()?;
        let segments: Vec<&str> = path.split('/').collect();
        paths
            .keys()
            .filter(|template| {
                let parts: Vec<&str> = template.split('/').collect();
                parts.len() == segments.len()
                    && parts
                        .iter()
                        .zip(&segments)
                        .all(|(t, s)| t == s || (t.starts_with('{') && t.ends_with('}')))
            })
            .min_by_key(|template| template.matches('{').count())
            .map(String::as_str)
    }

    /// Checks one response. `/api/` and module `/m/` paths must be in the
    /// spec, so an undocumented module raw route fails. Other paths (health,
    /// MCP, test hooks) pass unchecked.
    ///
    /// # Panics
    ///
    /// Unless `status` and `body` are documented for `method path`.
    pub fn check(&self, method: &Method, path: &str, status: StatusCode, body: &[u8]) {
        self.check_typed(method, path, status, Typed { content_type: None, body });
    }

    /// [`check`](Self::check) for a response with a content type. A body
    /// that isn't JSON must be documented under its media type and is not
    /// validated further.
    ///
    /// # Panics
    ///
    /// Unless `status` and `body` are documented for `method path`.
    pub fn check_typed(&self, method: &Method, path: &str, status: StatusCode, typed: Typed<'_>) {
        let Typed { content_type, body } = typed;
        let path = path.split('?').next().unwrap_or(path);
        if !path.starts_with("/api/") && !path.starts_with("/m/") {
            return;
        }
        let Some(template) = self.template(path) else {
            panic!("{method} {path}: path is not in the OpenAPI document");
        };
        let method_key = method.as_str().to_lowercase();
        let pointer = format!("/paths/{}/{method_key}", escape(template));
        let Some(operation) = self.spec.pointer(&pointer) else {
            panic!("{method} {path}: method is not documented for {template}");
        };
        let code = status.as_u16().to_string();
        let Some(response) = operation.pointer(&format!("/responses/{code}")) else {
            let body = String::from_utf8_lossy(body);
            panic!(
                "{method} {path}: status {status} is not documented for {template}; body: {body}"
            );
        };
        let media = content_type.and_then(|v| v.split(';').next()).map(str::trim);
        if let Some(media) = media.filter(|m| !body.is_empty() && *m != "application/json") {
            assert!(
                response.pointer(&format!("/content/{}", escape(media))).is_some(),
                "{method} {path}: {status} documents no {media} body"
            );
            return;
        }
        let Some(schema) = response.pointer("/content/application~1json/schema") else {
            assert!(
                body.is_empty(),
                "{method} {path}: {status} documents no body but got {}",
                String::from_utf8_lossy(body)
            );
            return;
        };
        let instance: Value = serde_json::from_slice(body).unwrap_or_else(|err| {
            panic!(
                "{method} {path}: {status} body is not JSON ({err}): {}",
                String::from_utf8_lossy(body)
            )
        });
        let validator = self.validator(&format!("{pointer}/responses/{code}"), schema);
        let errors: Vec<String> = validator
            .iter_errors(&instance)
            .map(|e| format!("{} at {}", e, e.instance_path()))
            .collect();
        assert!(
            errors.is_empty(),
            "{method} {path}: {status} body doesn't match the spec:\n  {}\nbody: {instance:#}",
            errors.join("\n  ")
        );
    }

    fn validator(&self, key: &str, schema: &Value) -> Arc<jsonschema::Validator> {
        let mut cache = self.validators.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(validator) = cache.get(key) {
            return Arc::clone(validator);
        }
        // Refs point at `#/components/schemas/...`, so the components ride
        // along at the root of the schema document.
        let document = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "components": self.spec.get("components").cloned().unwrap_or(Value::Null),
            "allOf": [schema],
        });
        let validator = jsonschema::options()
            .with_draft(jsonschema::Draft::Draft202012)
            .should_validate_formats(true)
            .build(&document)
            .unwrap_or_else(|err| panic!("compiling the schema at {key}: {err}"));
        let validator = Arc::new(validator);
        cache.insert(key.to_owned(), Arc::clone(&validator));
        validator
    }
}

/// JSON pointer escaping.
fn escape(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

/// A response the spec check passed.
#[derive(Debug, Clone)]
pub struct ApiResponse {
    /// The status.
    pub status: StatusCode,
    /// The headers.
    pub headers: HeaderMap,
    /// The JSON body, or `Null` when empty or not JSON.
    pub body: Value,
    /// The raw body as text.
    pub text: String,
}

impl ApiResponse {
    /// Asserts the status.
    ///
    /// # Panics
    ///
    /// Unless the status is `status`; the message carries the body.
    #[track_caller]
    #[expect(clippy::must_use_candidate, reason = "callers may assert without using the response")]
    pub fn expect(&self, status: StatusCode) -> &Self {
        assert_eq!(self.status, status, "unexpected status; body: {}", self.text);
        self
    }

    /// The body as `T`.
    ///
    /// # Panics
    ///
    /// When the body doesn't decode as `T`.
    #[track_caller]
    #[must_use]
    pub fn json<T: DeserializeOwned>(&self) -> T {
        serde_json::from_value(self.body.clone())
            .unwrap_or_else(|err| panic!("decoding {}: {err}", self.text))
    }

    /// The error code of an error body.
    #[must_use]
    pub fn error_code(&self) -> Option<&str> {
        self.body.pointer("/error/code").and_then(Value::as_str)
    }
}

impl std::ops::Index<&str> for ApiResponse {
    type Output = Value;

    fn index(&self, key: &str) -> &Value {
        self.body.get(key).unwrap_or(&Value::Null)
    }
}

/// A client for the test app. Every response goes through the spec check.
#[derive(Debug, Clone)]
pub struct SpecClient {
    server: Arc<TestServer>,
    checker: Arc<SpecChecker>,
    session: Option<Session>,
    extra_cookies: Vec<Session>,
    bearer: Option<String>,
    host: String,
    origin: String,
}

/// A session cookie the client sends.
#[derive(Debug, Clone)]
struct Session {
    cookie_name: String,
    value: String,
}

impl SpecClient {
    pub(crate) fn anonymous(
        server: Arc<TestServer>,
        checker: Arc<SpecChecker>,
        origin: String,
    ) -> Self {
        let host = host_of(&origin).to_owned();
        Self {
            server,
            checker,
            session: None,
            extra_cookies: Vec::new(),
            bearer: None,
            host,
            origin,
        }
    }

    /// The same client sending one more cookie next to the session cookie.
    #[must_use]
    pub fn with_cookie(&self, name: &str, value: &str) -> Self {
        let mut client = self.clone();
        client
            .extra_cookies
            .push(Session { cookie_name: name.to_owned(), value: value.to_owned() });
        client
    }

    /// The same client sending the session cookie `cookie_name` with `value`.
    #[must_use]
    pub fn with_session(&self, cookie_name: &str, value: &str) -> Self {
        let session = Session { cookie_name: cookie_name.to_owned(), value: value.to_owned() };
        Self { session: Some(session), ..self.clone() }
    }

    /// The same client sending `secret` as a bearer token.
    #[must_use]
    pub fn with_bearer(&self, secret: &str) -> Self {
        Self { bearer: Some(secret.to_owned()), ..self.clone() }
    }

    /// The same client sending `origin` as its `Origin` header on writes.
    /// `Host` stays the app's, so a different origin looks cross-site.
    #[must_use]
    pub fn with_origin(&self, origin: &str) -> Self {
        Self { origin: origin.to_owned(), ..self.clone() }
    }

    /// `GET path`.
    pub async fn get(&self, path: &str) -> ApiResponse {
        self.send(Method::GET, path, None).await
    }

    /// `POST path` with a JSON body.
    pub async fn post(&self, path: &str, body: &Value) -> ApiResponse {
        self.send(Method::POST, path, Some(body)).await
    }

    /// `PUT path` with a JSON body.
    pub async fn put(&self, path: &str, body: &Value) -> ApiResponse {
        self.send(Method::PUT, path, Some(body)).await
    }

    /// `PATCH path` with a JSON body.
    pub async fn patch(&self, path: &str, body: &Value) -> ApiResponse {
        self.send(Method::PATCH, path, Some(body)).await
    }

    /// `DELETE path`.
    pub async fn delete(&self, path: &str) -> ApiResponse {
        self.send(Method::DELETE, path, None).await
    }

    /// Sends a request and checks the response against the spec.
    ///
    /// # Panics
    ///
    /// When the response strays from the spec.
    pub async fn send(&self, method: Method, path: &str, body: Option<&Value>) -> ApiResponse {
        self.send_inner(method, path, body, true).await
    }

    /// Sends a request without the spec check, for paths the spec can't
    /// describe, such as the JSON 404 for unknown `/api` paths.
    pub async fn send_unchecked(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> ApiResponse {
        self.send_inner(method, path, body, false).await
    }

    /// Sends raw bytes with exactly the given headers, as a third-party sender
    /// would: no session, bearer token, `Host` or `Origin` of the client's,
    /// and no spec check.
    ///
    /// # Panics
    ///
    /// When a header isn't valid.
    pub async fn send_raw(
        &self,
        method: Method,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> ApiResponse {
        let mut request = self.server.method(method, path);
        for (name, value) in headers {
            let name = header::HeaderName::from_bytes(name.as_bytes())
                .unwrap_or_else(|err| panic!("header name {name:?}: {err}"));
            request = request.add_header(name, header_value(value));
        }
        let response = request.bytes(body.to_vec().into()).await;
        let bytes = response.as_bytes().clone();
        ApiResponse {
            status: response.status_code(),
            headers: response.headers().clone(),
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            text: String::from_utf8_lossy(&bytes).into_owned(),
        }
    }

    async fn send_inner(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        check: bool,
    ) -> ApiResponse {
        let mut request = self.server.method(method.clone(), path);
        let cookie = self
            .session
            .iter()
            .chain(&self.extra_cookies)
            .map(|cookie| format!("{}={}", cookie.cookie_name, cookie.value))
            .collect::<Vec<_>>()
            .join("; ");
        if !cookie.is_empty() {
            request = request.add_header(header::COOKIE, header_value(&cookie));
        }
        if let Some(token) = &self.bearer {
            request =
                request.add_header(header::AUTHORIZATION, header_value(&format!("Bearer {token}")));
        }
        request = request.add_header(header::HOST, header_value(&self.host));
        if !matches!(method, Method::GET | Method::HEAD | Method::OPTIONS) {
            request = request.add_header(header::ORIGIN, header_value(&self.origin));
        }
        if let Some(value) = body {
            request = request.json(value);
        }
        let response = request.await;
        let status = response.status_code();
        let bytes = response.as_bytes().clone();
        if check {
            let content_type =
                response.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok());
            self.checker.check_typed(&method, path, status, Typed { content_type, body: &bytes });
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        ApiResponse {
            status,
            headers: response.headers().clone(),
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            text,
        }
    }
}

/// A response body and its `Content-Type`, for [`SpecChecker::check_typed`].
#[derive(Debug, Clone, Copy)]
pub struct Typed<'a> {
    /// The `Content-Type` header; `None` is checked as JSON.
    pub content_type: Option<&'a str>,
    /// The body.
    pub body: &'a [u8],
}

fn header_value(text: &str) -> HeaderValue {
    HeaderValue::from_str(text).unwrap_or_else(|err| panic!("header value {text:?}: {err}"))
}

/// The authority of an origin such as `http://localhost:8484`.
fn host_of(origin: &str) -> &str {
    origin.split_once("://").map_or(origin, |(_, host)| host)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker() -> SpecChecker {
        SpecChecker::new(json!({
            "paths": {
                "/api/v1/things/{id}": { "get": { "responses": {
                    "200": { "description": "ok", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Thing" } } } },
                    "204": { "description": "none" },
                } } },
                "/api/v1/things/mine": { "get": { "responses": { "200": { "description": "ok" } } } },
            },
            "components": { "schemas": { "Thing": {
                "type": "object", "required": ["id"], "properties": { "id": { "type": "string", "format": "uuid" } },
            } } },
        }))
    }

    #[test]
    fn accepts_documented_responses() {
        checker().check(
            &Method::GET,
            "/api/v1/things/x?limit=1",
            StatusCode::OK,
            br#"{"id":"0190a5d0-0000-7000-8000-000000000001"}"#,
        );
        checker().check(&Method::GET, "/api/v1/things/x", StatusCode::NO_CONTENT, b"");
    }

    #[test]
    fn prefers_static_segments() {
        checker().check(&Method::GET, "/api/v1/things/mine", StatusCode::OK, b"");
    }

    #[test]
    #[should_panic(expected = "status 404 Not Found is not documented")]
    fn rejects_undocumented_statuses() {
        checker().check(&Method::GET, "/api/v1/things/x", StatusCode::NOT_FOUND, b"{}");
    }

    #[test]
    #[should_panic(expected = "path is not in the OpenAPI document")]
    fn rejects_undocumented_paths() {
        checker().check(&Method::GET, "/api/v1/other", StatusCode::OK, b"{}");
    }

    #[test]
    #[should_panic(expected = "method is not documented")]
    fn rejects_undocumented_methods() {
        checker().check(&Method::POST, "/api/v1/things/x", StatusCode::OK, b"{}");
    }

    #[test]
    #[should_panic(expected = "doesn't match the spec")]
    fn rejects_bodies_that_break_the_schema() {
        checker().check(
            &Method::GET,
            "/api/v1/things/x",
            StatusCode::OK,
            br#"{"id":"not-a-uuid"}"#,
        );
    }
}
