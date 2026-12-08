//! The web app, served as the fallback behind the API.
//!
//! Release builds embed `web/dist` with memory-serve (see `build.rs`); debug
//! builds read it from disk when it exists (`dev_web.rs`). The app routes on
//! the client, so any path the server doesn't own gets `index.html`.

mod dev_web;

use std::sync::OnceLock;

use axum::Router;
use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse as _, Response};
use memory_serve::CacheControl;

/// Path prefixes the server owns. A request under one that no route matched
/// is a 404 for the caller, never the app: a script that mistypes an API path
/// must not get HTML back with a 200.
const RESERVED: &[&str] = &["/api", "/mcp", "/auth", "/m", "/__test", "/healthz"];

const NOT_FOUND_BODY: &str = r#"{"error":{"code":"not_found","message":"not found"}}"#;

/// A router that serves the web app for every path it is asked about, except
/// the reserved prefixes, which answer 404 as JSON.
///
/// Mount it as the fallback of the API router, so the API's own routes win.
pub fn router() -> Router {
    spa().layer(middleware::from_fn(keep_reserved_out))
}

fn is_reserved(path: &str) -> bool {
    RESERVED.iter().any(|prefix| {
        path.strip_prefix(prefix).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

async fn keep_reserved_out(request: Request, next: Next) -> Response {
    if is_reserved(request.uri().path()) {
        return (
            StatusCode::NOT_FOUND,
            [(header::CONTENT_TYPE, "application/json")],
            NOT_FOUND_BODY,
        )
            .into_response();
    }
    next.run(request).await
}

fn spa() -> Router {
    #[cfg(debug_assertions)]
    if let Some(dist) = dev_web::dist() {
        return dev_web::router(dist);
    }
    embedded()
}

/// memory-serve leaks its assets into `'static` when it builds a router, so
/// it is built once per process.
#[expect(
    unused_qualifications,
    reason = "memory-serve's generated asset table spells out its own paths"
)]
fn embedded() -> Router {
    static WEB: OnceLock<Router> = OnceLock::new();
    WEB.get_or_init(|| {
        memory_serve::load!()
            .index_file(Some("/index.html"))
            // A deep link gets the page, and the page shows what it names.
            .fallback(Some("/index.html"))
            .fallback_status(StatusCode::OK)
            // The page names the hashed bundle of the release that served it,
            // so it must never outlive a deploy.
            .html_cache_control(CacheControl::NoCache)
            .into_router()
    })
    .clone()
}

#[cfg(test)]
mod tests {
    use axum_test::TestServer;

    use super::*;

    #[test]
    fn reserved_prefixes_match_whole_segments() {
        for path in ["/api", "/api/v1/me", "/mcp", "/auth/google/start", "/healthz", "/__test/x"] {
            assert!(is_reserved(path), "{path}");
        }
        for path in ["/", "/apple", "/w/a/p/b", "/sign-in", "/authors", "/mailing"] {
            assert!(!is_reserved(path), "{path}");
        }
    }

    #[tokio::test]
    async fn reserved_paths_answer_json_404_and_the_rest_the_app() {
        let server = TestServer::new(router());
        for path in ["/api/v1/nope", "/api/", "/mcp/x", "/auth/other", "/__test/x", "/healthz/x"] {
            let reply = server.get(path).await;
            reply.assert_status_not_found();
            reply.assert_header("content-type", "application/json");
            assert!(reply.text().contains("not_found"), "{path}");
        }
        for path in ["/", "/sign-in", "/w/acme/p/site/forms/42"] {
            let reply = server.get(path).await;
            reply.assert_status_ok();
            assert!(reply.text().contains("<html"), "{path} serves the page");
        }
    }
}
