//! `POST /auth/email/start` and `POST /auth/email/verify`: sign-in with a key
//! sent by email.
//!
//! Start answers the same for every plausible address. The work that tells
//! addresses apart (limits, admission, insert, send) runs in a tracked
//! background task, so neither the answer nor its timing shows whether an
//! address may sign in. Only the log does.

use anyhow::Context as _;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::response::{IntoResponse as _, Response};
use axum::routing::post;
use http::header::{CACHE_CONTROL, SET_COOKIE};
use http::request::Parts;
use http::{HeaderValue, StatusCode};
use serde::Deserialize;
use serde_json::json;

use super::email::{EmailKey, MAX_EMAIL, is_plausible_email, normalize_code, normalize_email};
use super::email_keys::{self, CodeOutcome, NewKey, Redeemed};
use super::request::{limit, user_agent};
use super::secret::{hash_secret, random_secret};
use super::{cookie, sanitize_next, session, users};
use crate::app::Platform;
use crate::error::ApiError;
use crate::mail::AuthMail;
use crate::validate::{FieldErrors, from_json};

/// Bodies are tiny: an address and a key. Raw routes sit outside the API's
/// body limit, so this one sets its own.
const MAX_BODY_BYTES: usize = 4096;

pub(super) fn router(platform: Platform) -> Router {
    Router::new()
        .route("/auth/email/start", post(start))
        .route("/auth/email/verify", post(verify))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(platform)
}

#[derive(Debug, Deserialize)]
struct StartBody {
    email: String,
    next: Option<String>,
}

#[derive(Debug, Deserialize)]
struct VerifyBody {
    token: Option<String>,
    email: Option<String>,
    code: Option<String>,
}

enum Credential {
    Link { token: String },
    Code { email: String, code: String },
}

impl VerifyBody {
    fn credential(self) -> Result<Credential, FieldErrors> {
        let mut errors = FieldErrors::default();
        match self {
            Self { token: Some(token), email: None, code: None } => {
                return Ok(Credential::Link { token });
            }
            Self { token: None, email: Some(email), code: Some(code) } => {
                return Ok(Credential::Code {
                    email: normalize_email(&email),
                    code: normalize_code(&code),
                });
            }
            Self { token: Some(_), .. } => {
                errors.add("token", "can't be sent with email or code");
            }
            Self { token: None, email, code } => {
                if email.is_none() {
                    errors.add("email", "is required with code");
                }
                if code.is_none() {
                    errors.add("code", "is required with email");
                }
                if email.is_none() && code.is_none() {
                    errors.add("token", "or email and code are required");
                }
            }
        }
        Err(errors)
    }
}

fn parse<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, Box<Response>> {
    let value = serde_json::from_slice(body).map_err(|_| {
        Box::new(ApiError::BadRequest("the body is not valid JSON".to_owned()).into_response())
    })?;
    from_json(value).map_err(|errors| Box::new(ApiError::Validation(errors).into_response()))
}

fn error_body(status: StatusCode, error: &str) -> Response {
    let mut response = (status, axum::Json(json!({ "error": error }))).into_response();
    response.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn unavailable() -> Response {
    error_body(StatusCode::NOT_FOUND, "unavailable")
}

fn expired() -> Response {
    error_body(StatusCode::UNAUTHORIZED, "expired")
}

/// Hands the address to the background task and sets the cookie that binds
/// the link to this browser.
async fn start(State(platform): State<Platform>, parts: Parts, body: Bytes) -> Response {
    let Some(auth) = platform.email() else { return unavailable() };
    if let Err(limited) = limit(&platform, &parts, |limits| &limits.email_start) {
        return *limited;
    }
    let body: StartBody = match parse(&body) {
        Ok(body) => body,
        Err(response) => return *response,
    };
    let email = normalize_email(&body.email);
    if !is_plausible_email(&email) {
        let mut errors = FieldErrors::default();
        let message = if email.len() > MAX_EMAIL { "is too long" } else { "is not an email" };
        errors.add("email", message);
        return ApiError::Validation(errors).into_response();
    }
    let browser = reusable_browser_secret(&parts, platform.cookie_secure(&parts.headers))
        .unwrap_or_else(random_secret);
    let request = StartRequest {
        email,
        next: sanitize_next(body.next.as_deref()),
        browser_hash: hash_secret(&browser),
    };
    let worker = platform.clone();
    platform.spawn_sign_in_work(async move { deliver(&worker, request).await });

    let secure = platform.cookie_secure(&parts.headers);
    let mut response = (StatusCode::ACCEPTED, axum::Json(json!({}))).into_response();
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(set) = cookie::set_email(secure, &browser, ttl_secs(auth.ttl)) {
        headers.append(SET_COOKIE, set);
    }
    response
}

/// The secret of an earlier start in this browser. A second start must keep
/// it, or the first mail's link would no longer match the cookie.
fn reusable_browser_secret(parts: &Parts, secure: bool) -> Option<String> {
    cookie::read_email(&parts.headers, secure).filter(|secret| is_browser_secret(secret))
}

/// The shape [`random_secret`] makes: 32 bytes as unpadded base64url.
fn is_browser_secret(value: &str) -> bool {
    value.len() == 43 && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn ttl_secs(ttl: std::time::Duration) -> i64 {
    i64::try_from(ttl.as_secs()).unwrap_or(i64::MAX)
}

struct StartRequest {
    email: String,
    next: String,
    browser_hash: String,
}

/// The background half of start. It logs what it decides, never the key.
async fn deliver(platform: &Platform, request: StartRequest) {
    let Some(auth) = platform.email() else { return };
    let email = request.email.as_str();
    if platform
        .limits()
        .email_start_per_email
        .allow(&format!("email:{email}"), platform.now())
        .is_err()
    {
        tracing::info!(email, outcome = "rate_limited", "email sign-in key not sent");
        return;
    }
    let key = EmailKey::generate();
    match store(platform, &request, &key).await {
        Ok(true) => {}
        Ok(false) => {
            tracing::info!(email, outcome = "not_admitted", "email sign-in key not sent");
            return;
        }
        Err(err) => {
            tracing::warn!(
                email,
                error = format!("{err:#}"),
                "storing the email sign-in key failed"
            );
            return;
        }
    }
    let mail = AuthMail {
        to: request.email.clone(),
        subject: "Your bizkit sign-in key".to_owned(),
        text: mail_text(&auth.link(&key.token), &key.display_code(), auth.ttl),
    };
    match auth.mailer.send(mail).await {
        Ok(()) => tracing::info!(email, outcome = "sent", "email sign-in key sent"),
        Err(err) => {
            tracing::warn!(
                email,
                error = format!("{err:#}"),
                "sending the email sign-in key failed"
            );
        }
    }
}

/// Inserts the key when the address may sign in: an existing user, or a
/// first policy match that allows sign-up. `false` when it may not.
async fn store(
    platform: &Platform,
    request: &StartRequest,
    key: &EmailKey,
) -> anyhow::Result<bool> {
    let Some(auth) = platform.email() else { return Ok(false) };
    let now = platform.now();
    let mut tx = platform.db().write().await.context("opening the write transaction")?;
    let known = users::find_by_email(&mut tx, &request.email)
        .await
        .context("looking up the user by email")?
        .is_some();
    let may_sign_up =
        auth.policies.match_email(&request.email).is_some_and(|policy| policy.sign_up);
    if !known && !may_sign_up {
        return Ok(false);
    }
    let row = NewKey {
        token_hash: &hash_secret(&key.token),
        code_hash: &hash_secret(&key.code),
        browser_hash: &request.browser_hash,
        email: &request.email,
        next: &request.next,
        expires_at: now.plus(auth.ttl),
    };
    email_keys::insert(&mut tx, &row, now).await.context("inserting the email sign-in key")?;
    tx.commit().await.context("committing the email sign-in key")?;
    Ok(true)
}

fn mail_text(link: &str, code: &str, ttl: std::time::Duration) -> String {
    let minutes = ttl.as_secs() / 60;
    format!(
        "Open this link in the browser where you asked to sign in:\n\n{link}\n\n\
         Or type this code on the sign-in page:\n\n{code}\n\n\
         The link and the code work once. Both expire in {minutes} minutes.\n\n\
         If you did not ask to sign in to bizkit, ignore this mail.\n"
    )
}

/// Redeems a link or a code and opens a session.
async fn verify(State(platform): State<Platform>, parts: Parts, body: Bytes) -> Response {
    if platform.email().is_none() {
        return unavailable();
    }
    if let Err(limited) = limit(&platform, &parts, |limits| &limits.email_verify) {
        return *limited;
    }
    let credential = match parse::<VerifyBody>(&body).and_then(|body| {
        body.credential().map_err(|e| Box::new(ApiError::Validation(e).into_response()))
    }) {
        Ok(credential) => credential,
        Err(response) => return *response,
    };
    let secure = platform.cookie_secure(&parts.headers);
    let browser_hash = match &credential {
        Credential::Link { .. } => match cookie::read_email(&parts.headers, secure) {
            Some(browser) => Some(hash_secret(&browser)),
            None => return expired(),
        },
        Credential::Code { .. } => None,
    };
    match redeem(&platform, &credential, browser_hash.as_deref(), user_agent(&parts).as_deref())
        .await
    {
        Ok(Some((session, next))) => signed_in(&platform, secure, &session, &next),
        Ok(None) => expired(),
        Err(err) => ApiError::Internal(err).into_response(),
    }
}

/// Spends the key and, when the address may sign in, opens the session. The
/// transaction commits on a refusal too: a wrong code must keep its attempt
/// and a spent key must stay spent.
async fn redeem(
    platform: &Platform,
    credential: &Credential,
    browser_hash: Option<&str>,
    user_agent: Option<&str>,
) -> anyhow::Result<Option<(session::NewSession, String)>> {
    let Some(auth) = platform.email() else { return Ok(None) };
    let now = platform.now();
    let mut tx = platform.db().write().await.context("opening the write transaction")?;
    let redeemed = match (credential, browser_hash) {
        (Credential::Link { token }, Some(browser_hash)) => {
            email_keys::take_by_token(&mut tx, &hash_secret(token), browser_hash, now)
                .await
                .context("redeeming the email sign-in link")?
        }
        (Credential::Code { email, code }, _) => {
            let outcome = email_keys::take_by_code(&mut tx, email, &hash_secret(code), now)
                .await
                .context("redeeming the email sign-in code")?;
            match outcome {
                CodeOutcome::Redeemed(redeemed) => Some(redeemed),
                CodeOutcome::Wrong | CodeOutcome::Missing => None,
            }
        }
        (Credential::Link { .. }, None) => None,
    };
    let Some(Redeemed { email, next }) = redeemed else {
        tx.commit().await.context("committing the refused email sign-in")?;
        return Ok(None);
    };
    let found = users::find_by_email(&mut tx, &email).await.context("looking up the user")?;
    let user_id = if let Some(id) = found {
        users::touch_sign_in(&mut tx, id, now).await.context("touching the user's sign-in")?;
        id
    } else if auth.policies.match_email(&email).is_some_and(|policy| policy.sign_up) {
        users::create_for_email(&mut tx, &email, now).await.context("creating the user")?
    } else {
        tracing::info!(email, outcome = "not_admitted", "email sign-in refused at redeem");
        tx.commit().await.context("committing the refused email sign-in")?;
        return Ok(None);
    };
    let opened =
        session::create(&mut tx, user_id, user_agent, now).await.context("opening the session")?;
    tx.commit().await.context("committing the email sign-in")?;
    tracing::info!(email, outcome = "signed_in", "email sign-in");
    Ok(Some((opened, next)))
}

fn signed_in(
    platform: &Platform,
    secure: bool,
    session: &session::NewSession,
    next: &str,
) -> Response {
    let max_age = (session.expires_at.0 - platform.now().0) / 1000;
    let mut response = axum::Json(json!({ "next": sanitize_next(Some(next)) })).into_response();
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(set) = cookie::set(secure, &session.secret, max_age) {
        headers.append(SET_COOKIE, set);
    }
    if let Some(clear) = cookie::clear_email(secure) {
        headers.append(SET_COOKIE, clear);
    }
    response
}
