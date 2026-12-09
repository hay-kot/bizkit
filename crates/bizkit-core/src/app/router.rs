//! Assembles the axum router and the OpenAPI document.

use axum::response::{IntoResponse as _, Response};
use axum::routing::{any, get};
use axum::{Router, middleware};
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::trace::TraceLayer;

use super::Platform;
use crate::auth::{authenticate, cross_origin_guard, routes as auth_routes};
use crate::error::ApiError;
use crate::module::{ModuleRoutes, PublicRoutes, Registration};
use crate::ops::http::{self, MAX_BODY_BYTES};
use crate::ops::mcp;

/// The OpenAPI document for everything registered, module routes included.
pub(super) fn spec_json(registration: &Registration) -> anyhow::Result<serde_json::Value> {
    let mut extra = Vec::new();
    for routes in &registration.routes {
        extra.push(nest_docs(&routes.nest(), &routes.docs));
    }
    for routes in &registration.public {
        extra.push(nest_docs(routes.prefix, &routes.docs));
    }
    crate::ops::openapi_document(&registration.registry, &extra)
}

/// Prefixes a module's documented paths with its nest.
fn nest_docs(nest: &str, docs: &serde_json::Value) -> serde_json::Value {
    let mut docs = docs.clone();
    if let Some(paths) = docs.get_mut("paths").and_then(serde_json::Value::as_object_mut) {
        let nested = std::mem::take(paths)
            .into_iter()
            .map(|(path, item)| {
                let path = if path == "/" { String::new() } else { path };
                (format!("{nest}{path}"), item)
            })
            .collect();
        *paths = nested;
    }
    docs
}

/// The whole router. The JSON API and MCP carry the body limit; module and
/// public routes set their own, since an ingest route has other needs.
///
/// Everything but the public routes sits behind the cross-origin guard and
/// authentication. Public routes belong to third-party pages, so they see
/// no cookies and no CSRF check. `extra_public` joins them.
pub(super) fn build(
    platform: &Platform,
    authenticated: &[ModuleRoutes],
    public: &[PublicRoutes],
    extra_public: Router,
) -> Router {
    let limit = RequestBodyLimitLayer::new(MAX_BODY_BYTES);
    let api = http::router(platform.registry_arc(), platform)
        .route("/api/{*rest}", any(not_found))
        .layer(limit);
    let mcp_service = mcp::service(platform.registry_arc(), platform, platform.shutdown_token());
    let mcp = Router::new()
        .route_service("/mcp", mcp_service)
        .route("/mcp/{*rest}", any(not_found))
        .layer(middleware::from_fn(mcp::require_token))
        .layer(limit);

    let mut protected = api.merge(mcp).merge(auth_routes::router(platform.clone()));
    for module_routes in authenticated {
        let router = module_routes.router.clone().layer(axum::Extension(platform.clone()));
        protected = protected.nest(&module_routes.nest(), router);
    }
    let protected = protected
        .layer(middleware::from_fn_with_state(platform.clone(), authenticate))
        .layer(middleware::from_fn(cross_origin_guard));

    let mut app = protected.merge(extra_public).route("/healthz", get(healthz));
    for public_routes in public {
        app = app.merge(public_routes.mount(platform));
    }
    app.layer(TraceLayer::new_for_http())
        .layer(PropagateRequestIdLayer::x_request_id())
        .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
}

/// Answers 200 with the build, so a health check or a person curling the
/// server can tell which release runs.
async fn healthz() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "status": "ok",
        "version": crate::build_info::VERSION,
        "commit": crate::build_info::COMMIT,
        "date": crate::build_info::DATE,
    }))
}

async fn not_found() -> Response {
    ApiError::NotFound.into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_docs_nest_under_the_prefix() {
        let docs =
            serde_json::json!({ "paths": { "/": { "post": {} }, "/submit": { "post": {} } } });
        let nested = nest_docs("/m/forms", &docs);
        let paths: Vec<&String> = nested["paths"].as_object().unwrap().keys().collect();
        assert_eq!(paths, ["/m/forms", "/m/forms/submit"], "nested paths");
    }
}
