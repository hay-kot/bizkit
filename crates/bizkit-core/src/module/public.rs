//! Public routes: third-party pages call them, so they sit outside
//! authentication. Core finds the owner of each request from a key in the
//! path and checks the module's feature, so handlers never do.

use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse as _, Response};
use futures::future::BoxFuture;

use crate::app::Platform;
use crate::db::ProjectScope;
use crate::error::ApiError;
use crate::ids::{ProjectId, WorkspaceId};
use crate::ops::feature_enabled;

/// What a resolver found for a public key, as stored in the module's row.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(clippy::struct_field_names, reason = "the fields are the row's own column names")]
pub struct PublicTarget {
    /// The row's workspace.
    pub workspace_id: WorkspaceId,
    /// The row's project.
    pub project_id: ProjectId,
    /// The entity the key names, such as a form ID. Opaque to core.
    pub entity_id: String,
}

/// Who a public request is for. Core inserts it as a request extension after
/// the key resolves and the module's feature checks out, together with the
/// [`Platform`] as `Extension<Platform>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicOwner {
    /// The workspace and project the key belongs to.
    pub scope: ProjectScope,
    /// The entity the key names.
    pub entity_id: String,
}

/// Turns the key in a public path into the row that owns it.
pub trait PublicResolver: Send + Sync + 'static {
    /// Looks up `key`, the first path segment after the module's prefix.
    /// `None` answers 404, so a wrong key looks like no route at all.
    ///
    /// The lookup is by an unguessable key that arrives before the workspace
    /// is known, so it is the one query that may skip the `workspace_id`
    /// filter: the target comes from the row it finds.
    ///
    /// # Errors
    ///
    /// When the lookup fails; the caller sees a 500.
    fn resolve<'a>(
        &'a self,
        platform: &'a Platform,
        key: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<Option<PublicTarget>>>;
}

/// A module's public routes, waiting to be mounted.
pub(crate) struct PublicRoutes {
    pub(crate) module: &'static str,
    pub(crate) prefix: &'static str,
    pub(crate) router: Router,
    pub(crate) resolver: Arc<dyn PublicResolver>,
    pub(crate) docs: serde_json::Value,
}

impl std::fmt::Debug for PublicRoutes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PublicRoutes")
            .field("module", &self.module)
            .field("prefix", &self.prefix)
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
struct Resolving {
    platform: Platform,
    module: &'static str,
    prefix: &'static str,
    resolver: Arc<dyn PublicResolver>,
}

impl PublicRoutes {
    /// The module's router nested at its prefix, behind the key check.
    pub(crate) fn mount(&self, platform: &Platform) -> Router {
        let state = Resolving {
            platform: platform.clone(),
            module: self.module,
            prefix: self.prefix,
            resolver: Arc::clone(&self.resolver),
        };
        Router::new()
            .nest(self.prefix, self.router.clone())
            .layer(middleware::from_fn_with_state(state, resolve_owner))
    }
}

async fn resolve_owner(
    State(state): State<Resolving>,
    mut request: Request,
    next: Next,
) -> Response {
    match owner_of(&state, request.uri().path()).await {
        Ok(owner) => {
            request.extensions_mut().insert(owner);
            request.extensions_mut().insert(state.platform.clone());
            next.run(request).await
        }
        Err(err) => {
            if let ApiError::Internal(_) = &err {
                tracing::error!(module = state.module, error = %err, "resolving a public key");
            }
            err.into_response()
        }
    }
}

async fn owner_of(state: &Resolving, path: &str) -> Result<PublicOwner, ApiError> {
    let key = key_in(state.prefix, path).ok_or(ApiError::NotFound)?;
    let target = state
        .resolver
        .resolve(&state.platform, key)
        .await
        .map_err(ApiError::Internal)?
        .ok_or(ApiError::NotFound)?;
    if !feature_enabled(state.platform.access(), target.workspace_id, state.module).await? {
        return Err(ApiError::NotFound);
    }
    Ok(PublicOwner {
        scope: ProjectScope::new(target.workspace_id, target.project_id),
        entity_id: target.entity_id,
    })
}

/// The first path segment after `prefix`.
fn key_in<'a>(prefix: &str, path: &'a str) -> Option<&'a str> {
    let rest = path.strip_prefix(prefix)?.strip_prefix('/')?;
    let key = rest.split('/').next().filter(|key| !key.is_empty())?;
    Some(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_the_first_segment_after_the_prefix() {
        assert_eq!(key_in("/f", "/f/abc"), Some("abc"), "bare key");
        assert_eq!(key_in("/f", "/f/abc/submit"), Some("abc"), "key then path");
        assert_eq!(key_in("/f", "/f/"), None, "empty key");
        assert_eq!(key_in("/f", "/f"), None, "no key");
        assert_eq!(key_in("/f", "/fx/abc"), None, "another prefix");
    }
}

#[cfg(test)]
mod routing_tests {
    use axum::http::{HeaderName, HeaderValue, StatusCode};
    use serde_json::{Value, json};

    use crate::testing::World;

    #[tokio::test]
    async fn a_known_key_reaches_the_handler_with_its_owner() {
        let world = World::new().await;
        let response = world.server.get("/w/wk_good/hello").await;
        response.assert_status_ok();
        response.assert_json(&json!({
            "entity_id": "widget-1",
            "scope": format!("{}/{}", world.workspace, world.project),
        }));
    }

    #[tokio::test]
    async fn an_unknown_key_is_404() {
        let world = World::new().await;
        let response = world.server.get("/w/wk_nope/hello").await;
        response.assert_status(StatusCode::NOT_FOUND);
        assert_eq!(response.json::<Value>()["error"]["code"], "not_found", "error body");
        world.server.get("/w/").await.assert_status(StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn a_module_turned_off_hides_its_public_routes() {
        let world = World::new().await;
        world.access.disable_feature(world.workspace, "widgets");
        world.server.get("/w/wk_good/hello").await.assert_status(StatusCode::NOT_FOUND);
        world.access.enable_feature(world.workspace, "widgets");
        world.server.get("/w/wk_good/hello").await.assert_status_ok();
    }

    #[tokio::test]
    async fn a_failing_lookup_is_a_500_that_hides_the_cause() {
        let world = World::new().await;
        let response = world.server.get("/w/wk_error/hello").await;
        response.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(response.json::<Value>()["error"]["message"], "internal error", "no leak");
    }

    #[tokio::test]
    async fn public_routes_ignore_the_caller() {
        let world = World::new().await;
        let response = world.server.get("/w/wk_good/hello").add_header(
            HeaderName::from_static("x-test-principal"),
            HeaderValue::from_static("admin"),
        );
        response.await.assert_status_ok();
    }
}
