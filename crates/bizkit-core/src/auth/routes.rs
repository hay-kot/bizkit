//! The browser-facing sign-in routes. They are raw routes, not operations:
//! they answer with redirects and a cookie, not JSON.

use std::net::{IpAddr, SocketAddr};

use axum::Router;
use axum::extract::{ConnectInfo, Query, State};
use axum::response::{IntoResponse as _, Response};
use axum::routing::get;
use http::header::{CACHE_CONTROL, LOCATION, SET_COOKIE, USER_AGENT};
use http::request::Parts;
use http::{HeaderValue, StatusCode};
use serde::Deserialize;

use super::identity::{Identity, SignInFailure};
use super::oidc::Authorization;
use super::secret::hash_secret;
use super::{cookie, flows, sanitize_next, session, users};
use crate::app::Platform;
use crate::error::ApiError;
use crate::limit::{Limiter, Limits};

/// The longest `login_hint` passed on to Google, the length of an email address.
const MAX_HINT: usize = 254;
const MAX_USER_AGENT: usize = 200;

/// `GET /auth/google/start` and `GET /auth/google/callback`.
pub(crate) fn router(platform: Platform) -> Router {
    Router::new()
        .route("/auth/google/start", get(start))
        .route("/auth/google/callback", get(callback))
        .with_state(platform)
}

#[derive(Debug, Deserialize)]
struct StartQuery {
    next: Option<String>,
    login_hint: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// Sends the browser to Google, after storing the attempt for the callback.
async fn start(
    State(platform): State<Platform>,
    parts: Parts,
    Query(query): Query<StartQuery>,
) -> Response {
    if let Err(limited) = limit(&platform, &parts, |limits| &limits.sign_in_start) {
        return *limited;
    }
    let Some(oidc) = platform.oidc() else {
        return sign_in_error(SignInFailure::Unavailable);
    };
    let hint = query.login_hint.as_deref().filter(|hint| plausible_hint(hint));
    let authorization = match oidc.begin(platform.now(), hint).await {
        Ok(authorization) => authorization,
        Err(err) => return failed("starting sign-in", &err),
    };
    let next = sanitize_next(query.next.as_deref());
    match store_flow(&platform, &authorization, &next).await {
        Ok(()) => redirect(authorization.url.as_str()),
        Err(err) => failed("storing the sign-in attempt", &err),
    }
}

async fn store_flow(
    platform: &Platform,
    authorization: &Authorization,
    next: &str,
) -> anyhow::Result<()> {
    let mut tx = platform.db().write().await?;
    let now = platform.now();
    let flow = flows::NewFlow {
        state_hash: &hash_secret(&authorization.state),
        nonce: &authorization.nonce,
        pkce_verifier: &authorization.pkce_verifier,
        next,
    };
    flows::insert(&mut tx, &flow, now).await?;
    tx.commit().await
}

/// Finishes the attempt: exchanges the code, checks the account and starts a
/// session.
async fn callback(
    State(platform): State<Platform>,
    parts: Parts,
    Query(query): Query<CallbackQuery>,
) -> Response {
    if let Err(limited) = limit(&platform, &parts, |limits| &limits.sign_in_callback) {
        return *limited;
    }
    let Some(oidc) = platform.oidc() else {
        return sign_in_error(SignInFailure::Unavailable);
    };
    let Some(state) = query.state.as_deref() else {
        return sign_in_error(SignInFailure::Expired);
    };
    let flow = match take_flow(&platform, state).await {
        Ok(Some(flow)) => flow,
        Ok(None) => return sign_in_error(SignInFailure::Expired),
        Err(err) => return failed("reading the sign-in attempt", &err),
    };
    let (Some(code), None) = (query.code.as_deref(), query.error.as_deref()) else {
        tracing::info!(error = query.error.as_deref(), "sign-in refused at the provider");
        return sign_in_error(SignInFailure::Failed);
    };
    let identity = match oidc.complete(platform.now(), code, &flow.nonce, &flow.pkce_verifier).await
    {
        Ok(identity) => identity,
        Err(err) => return failed("completing sign-in", &err),
    };
    if let Err(failure) = identity.admit(oidc.allowed_domains()) {
        tracing::info!(hd = identity.hd.as_deref(), "sign-in refused: account not allowed");
        return sign_in_error(failure);
    }
    let user_agent = parts
        .headers
        .get(USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .map(|agent| agent.chars().take(MAX_USER_AGENT).collect::<String>());
    let hd = identity.hd.as_deref().unwrap_or_default().to_lowercase();
    match open_session(&platform, &identity, &hd, user_agent.as_deref()).await {
        Ok(session) => signed_in(&platform, &parts, &session, &flow.next),
        Err(err) if err.downcast_ref::<users::LinkError>().is_some_and(is_email_taken) => {
            tracing::warn!(
                error = format!("{err:#}"),
                "sign-in refused: email belongs to another account"
            );
            sign_in_error(SignInFailure::Failed)
        }
        Err(err) => failed("creating the session", &err),
    }
}

const fn is_email_taken(err: &users::LinkError) -> bool {
    matches!(err, users::LinkError::EmailTaken { .. })
}

/// Deletes the attempt in its own transaction, so a callback replayed after a
/// failure further on still finds nothing.
async fn take_flow(platform: &Platform, state: &str) -> anyhow::Result<Option<flows::Flow>> {
    let mut tx = platform.db().write().await?;
    let flow = flows::take(&mut tx, &hash_secret(state), platform.now()).await?;
    tx.commit().await?;
    Ok(flow)
}

async fn open_session(
    platform: &Platform,
    identity: &Identity,
    hd: &str,
    user_agent: Option<&str>,
) -> anyhow::Result<session::NewSession> {
    let now = platform.now();
    let mut person = identity.clone();
    person.email = person.email.trim().to_lowercase();
    let mut tx = platform.db().write().await?;
    let user_id = users::upsert_google(&mut tx, &person, hd, now).await?;
    let opened = session::create(&mut tx, user_id, user_agent, now).await?;
    tx.commit().await?;
    Ok(opened)
}

fn signed_in(
    platform: &Platform,
    parts: &Parts,
    session: &session::NewSession,
    next: &str,
) -> Response {
    let secure = platform.cookie_secure(&parts.headers);
    let max_age = (session.expires_at.0 - platform.now().0) / 1000;
    let mut response = redirect(&sanitize_next(Some(next)));
    if let Some(set) = cookie::set(secure, &session.secret, max_age) {
        response.headers_mut().append(SET_COOKIE, set);
    }
    response
}

fn limit(
    platform: &Platform,
    parts: &Parts,
    pick: impl FnOnce(&Limits) -> &Limiter,
) -> Result<(), Box<Response>> {
    let peer = parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map_or_else(|| IpAddr::from([0, 0, 0, 0]), |info| info.0.ip());
    let key = platform.client_key(peer, &parts.headers);
    pick(platform.limits()).allow(&key, platform.now()).map_err(|retry_after_secs| {
        Box::new(ApiError::RateLimited { retry_after_secs }.into_response())
    })
}

/// A hint is a hint: drop one that could not be an address instead of
/// refusing the sign-in.
fn plausible_hint(hint: &str) -> bool {
    !hint.is_empty() && hint.len() <= MAX_HINT && !hint.chars().any(char::is_control)
}

fn failed(what: &str, err: &anyhow::Error) -> Response {
    tracing::warn!(error = format!("{err:#}"), "{what} failed");
    sign_in_error(SignInFailure::Failed)
}

fn sign_in_error(failure: SignInFailure) -> Response {
    redirect(&format!("/sign-in?error={}", failure.code()))
}

/// A 302 that no cache keeps.
fn redirect(location: &str) -> Response {
    let mut response = StatusCode::FOUND.into_response();
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        LOCATION,
        HeaderValue::from_str(location).unwrap_or_else(|_| HeaderValue::from_static("/")),
    );
    response
}
