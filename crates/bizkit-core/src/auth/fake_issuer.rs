//! A fake issuer for tests and the dev stack, compiled only with the
//! `test-hooks` feature.
//!
//! It serves discovery, a key set, an authorization page that approves at
//! once and a token endpoint, so the real sign-in code runs end to end, PKCE,
//! nonce and `hd` checks included.
//!
//! The two RSA keys under this directory are for this fake alone: they sign
//! ID tokens nobody trusts. They are committed on purpose and protect
//! nothing.

mod client;
mod page;
mod token;

pub use self::token::subject_for;

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context as _, anyhow};
use axum::Router;
use axum::extract::{Query, State};
use axum::response::{Html, IntoResponse as _, Response};
use axum::routing::{get, post};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use http::header::{CACHE_CONTROL, LOCATION};
use http::{HeaderMap, HeaderValue, StatusCode};
use openidconnect::JsonWebKeyId;
use openidconnect::core::{CoreJsonWebKeySet, CoreRsaPrivateSigningKey};
use serde_json::json;
use sha2::{Digest as _, Sha256};
use url::Url;

use super::OidcHttp;
use super::secret::random_secret;
use crate::config::Config;

/// Where the fake lives under the app's public URL.
pub const MOUNT_PATH: &str = "/__test/oidc";

const KEY_PEMS: [&str; 2] = [
    include_str!("fake_issuer/test_only_rsa_key.pem"),
    include_str!("fake_issuer/test_only_rsa_key_2.pem"),
];

#[derive(Debug)]
struct PendingCode {
    email: String,
    client_id: String,
    redirect_uri: String,
    nonce: String,
    code_challenge: String,
}

struct Inner {
    issuer: String,
    redirect_uri: String,
    keys: Vec<CoreRsaPrivateSigningKey>,
    /// Index of the key that signs; the key set lists keys up to it.
    active_key: AtomicUsize,
    codes: Mutex<HashMap<String, PendingCode>>,
    wrong_nonce: AtomicBool,
    jwks_requests: AtomicUsize,
}

/// The fake issuer. Cloning shares its state.
#[derive(Clone)]
pub struct FakeIssuer {
    inner: Arc<Inner>,
}

impl fmt::Debug for FakeIssuer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FakeIssuer").field("issuer", &self.inner.issuer).finish_non_exhaustive()
    }
}

impl FakeIssuer {
    /// An issuer named `issuer`, which must end in [`MOUNT_PATH`]. Sign-in
    /// callbacks go to the same origin.
    ///
    /// # Errors
    ///
    /// When `issuer` is not `<origin>/__test/oidc` or a key fails to load.
    pub fn new(issuer: &str) -> anyhow::Result<Self> {
        let origin = issuer
            .strip_suffix(MOUNT_PATH)
            .ok_or_else(|| anyhow!("the fake issuer must live at <origin>{MOUNT_PATH}"))?;
        let keys = KEY_PEMS
            .iter()
            .enumerate()
            .map(|(index, pem)| {
                let kid = JsonWebKeyId::new(format!("test-key-{}", index + 1));
                CoreRsaPrivateSigningKey::from_pem(pem, Some(kid)).map_err(|err| anyhow!(err))
            })
            .collect::<anyhow::Result<Vec<_>>>()
            .context("loading the fake issuer keys")?;
        Ok(Self {
            inner: Arc::new(Inner {
                issuer: issuer.to_owned(),
                redirect_uri: format!("{origin}/auth/google/callback"),
                keys,
                active_key: AtomicUsize::new(0),
                codes: Mutex::default(),
                wrong_nonce: AtomicBool::new(false),
                jwks_requests: AtomicUsize::new(0),
            }),
        })
    }

    /// Makes the next ID token carry a nonce the sign-in did not send.
    pub fn tamper_next_nonce(&self) {
        self.inner.wrong_nonce.store(true, Ordering::SeqCst);
    }

    /// Starts signing with a second key and publishes it in the key set,
    /// as a provider rotating keys does.
    pub fn rotate_key(&self) {
        self.inner.active_key.store(1, Ordering::SeqCst);
    }

    /// How many times the key set was fetched.
    #[must_use]
    pub fn jwks_requests(&self) -> usize {
        self.inner.jwks_requests.load(Ordering::SeqCst)
    }

    /// The routes, to nest at [`MOUNT_PATH`].
    pub fn router(&self) -> Router {
        let routes = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/jwks", get(jwks))
            .route("/authorize", get(authorize))
            .route("/token", post(token))
            .with_state(self.clone());
        Router::new().nest(MOUNT_PATH, routes)
    }

    /// An HTTP client that answers from this issuer in process, so tests
    /// need no socket.
    #[must_use]
    pub fn http_client(&self) -> Arc<dyn OidcHttp> {
        Arc::new(client::InProcess::new(self.router()))
    }

    fn lock_codes(&self) -> std::sync::MutexGuard<'_, HashMap<String, PendingCode>> {
        self.inner.codes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn active_key(&self) -> Option<(&CoreRsaPrivateSigningKey, String)> {
        let last = self.inner.keys.len().saturating_sub(1);
        let index = self.inner.active_key.load(Ordering::SeqCst).min(last);
        let key = self.inner.keys.get(index)?;
        Some((key, format!("test-key-{}", index + 1)))
    }
}

/// The router to merge into the app: the fake at [`MOUNT_PATH`] when
/// `auth.google.issuer` names it, nothing otherwise.
pub(crate) fn mount(config: &Config, given: Option<FakeIssuer>) -> Router {
    let (Some(google), Some(public_url)) = (&config.auth.google, &config.public_url) else {
        return Router::new();
    };
    let own = format!("{}{MOUNT_PATH}", public_url.as_str().trim_end_matches('/'));
    if google.issuer != own {
        return Router::new();
    }
    match given.map_or_else(|| FakeIssuer::new(&own), Ok) {
        Ok(issuer) => issuer.router(),
        Err(err) => {
            tracing::error!(error = format!("{err:#}"), "starting the fake issuer");
            Router::new()
        }
    }
}

async fn discovery(State(fake): State<FakeIssuer>) -> Response {
    let issuer = &fake.inner.issuer;
    axum::Json(json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/authorize"),
        "token_endpoint": format!("{issuer}/token"),
        "jwks_uri": format!("{issuer}/jwks"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["RS256"],
        "scopes_supported": ["openid", "email", "profile"],
        "token_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post"],
        "claims_supported": ["sub", "email", "email_verified", "name", "picture", "hd"],
    }))
    .into_response()
}

async fn jwks(State(fake): State<FakeIssuer>) -> Response {
    fake.inner.jwks_requests.fetch_add(1, Ordering::SeqCst);
    let active = fake.inner.active_key.load(Ordering::SeqCst);
    let keys = fake
        .inner
        .keys
        .iter()
        .take(active + 1)
        .map(openidconnect::PrivateSigningKey::as_verification_key)
        .collect();
    axum::Json(CoreJsonWebKeySet::new(keys)).into_response()
}

async fn authorize(
    State(fake): State<FakeIssuer>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let get = |name: &str| params.get(name).map_or("", String::as_str);
    let valid = get("response_type") == "code"
        && get("redirect_uri") == fake.inner.redirect_uri
        && get("code_challenge_method") == "S256"
        && ["client_id", "code_challenge", "state", "nonce"]
            .iter()
            .all(|name| !get(name).is_empty());
    if !valid {
        return (StatusCode::BAD_REQUEST, "invalid authorization request").into_response();
    }
    let email = get("login_hint").trim().to_lowercase();
    if email.is_empty() {
        return Html(page::sign_in_form(&fake.inner.issuer, &params)).into_response();
    }
    if !email.split_once('@').is_some_and(|(local, domain)| !local.is_empty() && !domain.is_empty())
    {
        return (StatusCode::BAD_REQUEST, "login_hint must be an email address").into_response();
    }
    let code = random_secret();
    fake.lock_codes().insert(
        code.clone(),
        PendingCode {
            email,
            client_id: get("client_id").to_owned(),
            redirect_uri: get("redirect_uri").to_owned(),
            nonce: get("nonce").to_owned(),
            code_challenge: get("code_challenge").to_owned(),
        },
    );
    let Ok(mut back) = Url::parse(get("redirect_uri")) else {
        return (StatusCode::BAD_REQUEST, "redirect_uri is not a URL").into_response();
    };
    back.query_pairs_mut().append_pair("code", &code).append_pair("state", get("state"));
    let mut response = StatusCode::FOUND.into_response();
    response.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Ok(location) = HeaderValue::from_str(back.as_str()) {
        response.headers_mut().insert(LOCATION, location);
    }
    response
}

async fn token(
    State(fake): State<FakeIssuer>,
    headers: HeaderMap,
    axum::Form(form): axum::Form<HashMap<String, String>>,
) -> Response {
    let reject = |error: &str| {
        (StatusCode::BAD_REQUEST, axum::Json(json!({ "error": error }))).into_response()
    };
    let field = |name: &str| form.get(name).map_or("", String::as_str);
    if field("grant_type") != "authorization_code" {
        return reject("unsupported_grant_type");
    }
    let client_id = basic_client_id(&headers).unwrap_or_else(|| field("client_id").to_owned());
    let Some(pending) = fake.lock_codes().remove(field("code")) else {
        return reject("invalid_grant");
    };
    let verifier_challenge =
        URL_SAFE_NO_PAD.encode(Sha256::digest(field("code_verifier").as_bytes()));
    if pending.client_id != client_id
        || pending.redirect_uri != field("redirect_uri")
        || pending.code_challenge != verifier_challenge
    {
        return reject("invalid_grant");
    }
    let wrong_nonce = fake.inner.wrong_nonce.swap(false, Ordering::SeqCst);
    match token::id_token(&fake, &pending, wrong_nonce) {
        Ok(id_token) => axum::Json(json!({
            "access_token": random_secret(),
            "token_type": "Bearer",
            "expires_in": 3600,
            "id_token": id_token,
        }))
        .into_response(),
        Err(err) => {
            tracing::error!(error = format!("{err:#}"), "signing a fake ID token");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// The client ID from `Authorization: Basic`, which `openidconnect` uses.
fn basic_client_id(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(http::header::AUTHORIZATION)?.to_str().ok()?;
    let encoded = value.strip_prefix("Basic ")?;
    let decoded =
        String::from_utf8(base64::engine::general_purpose::STANDARD.decode(encoded).ok()?).ok()?;
    let (id, _secret) = decoded.split_once(':')?;
    Some(id.to_owned())
}
