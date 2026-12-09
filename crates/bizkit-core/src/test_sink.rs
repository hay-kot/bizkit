//! A request sink for end-to-end tests, compiled only with the `test-hooks`
//! feature and served at `/__test/sink/{name}`.
//!
//! POST records the request, GET lists what was recorded and DELETE clears
//! it. Scripts' `ctx.fetch` posts here, and a test reads back what arrived.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse as _, Response};
use axum::routing::any;
use bytes::Bytes;
use serde::Serialize;

/// Requests kept per sink name; the oldest drop first.
const MAX_REQUESTS: usize = 100;
/// Body bytes kept per request.
const MAX_BODY: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
struct Recorded {
    method: String,
    headers: Vec<(String, String)>,
    body: String,
}

type Sinks = Arc<Mutex<HashMap<String, VecDeque<Recorded>>>>;

pub(crate) fn router() -> Router {
    Router::new().route("/__test/sink/{name}", any(handle)).with_state(Sinks::default())
}

fn lock(sinks: &Sinks) -> MutexGuard<'_, HashMap<String, VecDeque<Recorded>>> {
    sinks.lock().unwrap_or_else(PoisonError::into_inner)
}

fn list(sinks: &Sinks, name: &str) -> Vec<Recorded> {
    lock(sinks).get(name).map_or_else(Vec::new, |queue| queue.iter().cloned().collect())
}

fn clear(sinks: &Sinks, name: &str) {
    lock(sinks).remove(name);
}

fn record(sinks: &Sinks, name: String, recorded: Recorded) {
    let mut all = lock(sinks);
    let queue = all.entry(name).or_default();
    if queue.len() >= MAX_REQUESTS {
        queue.pop_front();
    }
    queue.push_back(recorded);
    drop(all);
}

async fn handle(
    State(sinks): State<Sinks>,
    Path(name): Path<String>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    match method {
        Method::GET => {
            axum::Json(serde_json::json!({ "requests": list(&sinks, &name) })).into_response()
        }
        Method::DELETE => {
            clear(&sinks, &name);
            StatusCode::NO_CONTENT.into_response()
        }
        Method::POST => {
            let kept = body.get(..MAX_BODY).unwrap_or(&body);
            let recorded = Recorded {
                method: method.to_string(),
                headers: headers
                    .iter()
                    .map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into()))
                    .collect(),
                body: String::from_utf8_lossy(kept).into_owned(),
            };
            record(&sinks, name, recorded);
            StatusCode::OK.into_response()
        }
        _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use axum_test::TestServer;
    use serde_json::{Value, json};

    use super::*;

    fn server() -> TestServer {
        TestServer::new(router())
    }

    #[tokio::test]
    async fn records_posts_and_returns_and_clears_them() {
        let server = server();
        server
            .post("/__test/sink/a")
            .content_type("text/plain")
            .text("hello")
            .await
            .assert_status_ok();
        server.post("/__test/sink/a").add_header("x-n", "2").bytes(Bytes::from("two")).await;
        server.post("/__test/sink/b").text("other").await;

        let seen: Value = server.get("/__test/sink/a").await.json();
        let requests = seen["requests"].as_array().unwrap();
        assert_eq!(requests.len(), 2, "only a's requests");
        assert_eq!(requests[0]["method"], "POST");
        assert_eq!(requests[0]["body"], "hello");
        assert!(
            requests[0]["headers"]
                .as_array()
                .unwrap()
                .contains(&json!(["content-type", "text/plain"]))
        );
        assert!(requests[1]["headers"].as_array().unwrap().contains(&json!(["x-n", "2"])));

        server.delete("/__test/sink/a").await.assert_status(StatusCode::NO_CONTENT);
        let after: Value = server.get("/__test/sink/a").await.json();
        assert_eq!(after, json!({ "requests": [] }), "cleared");
        let other: Value = server.get("/__test/sink/b").await.json();
        assert_eq!(other["requests"].as_array().unwrap().len(), 1, "b untouched");
    }

    #[tokio::test]
    async fn bounds_the_count_and_the_body_size() {
        let server = server();
        for n in 0..=MAX_REQUESTS {
            server.post("/__test/sink/a").text(n.to_string()).await;
        }
        let seen: Value = server.get("/__test/sink/a").await.json();
        let requests = seen["requests"].as_array().unwrap();
        assert_eq!(requests.len(), MAX_REQUESTS);
        assert_eq!(requests[0]["body"], "1", "the oldest dropped");

        server.delete("/__test/sink/a").await;
        server.post("/__test/sink/a").text("x".repeat(MAX_BODY + 10)).await;
        let truncated: Value = server.get("/__test/sink/a").await.json();
        assert_eq!(truncated["requests"][0]["body"].as_str().unwrap().len(), MAX_BODY);
    }
}
