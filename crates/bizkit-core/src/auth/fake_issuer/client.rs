//! An [`OidcHttp`] that calls the fake issuer's router directly.

use axum::Router;
use axum::body::{Body, to_bytes};
use futures::future::BoxFuture;
use tower::ServiceExt as _;

use crate::auth::{OidcHttp, OidcHttpError};

const MAX_BODY: usize = 1024 * 1024;

#[derive(Debug)]
pub(super) struct InProcess {
    router: Router,
}

impl InProcess {
    pub(super) const fn new(router: Router) -> Self {
        Self { router }
    }
}

impl OidcHttp for InProcess {
    fn call(
        &self,
        request: http::Request<Vec<u8>>,
    ) -> BoxFuture<'_, Result<http::Response<Vec<u8>>, OidcHttpError>> {
        Box::pin(async move {
            let (head, payload) = request.into_parts();
            // The router matches on the path, so the scheme and host a real
            // client would connect to are not needed.
            let routed = http::Request::from_parts(head, Body::from(payload));
            let response =
                self.router.clone().oneshot(routed).await.unwrap_or_else(|never| match never {});
            let (response_head, response_body) = response.into_parts();
            let bytes = to_bytes(response_body, MAX_BODY)
                .await
                .map_err(|err| OidcHttpError(err.to_string()))?;
            Ok(http::Response::from_parts(response_head, bytes.to_vec()))
        })
    }
}
