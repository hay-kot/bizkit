//! Helpers the browser-facing sign-in routes share.

use std::net::{IpAddr, SocketAddr};

use axum::extract::ConnectInfo;
use axum::response::{IntoResponse as _, Response};
use http::header::USER_AGENT;
use http::request::Parts;

use crate::app::Platform;
use crate::error::ApiError;
use crate::limit::{Limiter, Limits};

const MAX_USER_AGENT: usize = 200;

/// The key per-client limits count this request under.
pub(super) fn client_key(platform: &Platform, parts: &Parts) -> String {
    let peer = parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map_or_else(|| IpAddr::from([0, 0, 0, 0]), |info| info.0.ip());
    platform.client_key(peer, &parts.headers)
}

/// Spends one call of the per-client limiter `pick` chooses, or builds the 429.
pub(super) fn limit(
    platform: &Platform,
    parts: &Parts,
    pick: impl FnOnce(&Limits) -> &Limiter,
) -> Result<(), Box<Response>> {
    let key = client_key(platform, parts);
    pick(platform.limits()).allow(&key, platform.now()).map_err(|retry_after_secs| {
        Box::new(ApiError::RateLimited { retry_after_secs }.into_response())
    })
}

/// The `User-Agent`, cut to a length the sessions list can show.
pub(super) fn user_agent(parts: &Parts) -> Option<String> {
    parts
        .headers
        .get(USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .map(|agent| agent.chars().take(MAX_USER_AGENT).collect())
}
