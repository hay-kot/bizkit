//! Sign-in helpers: the real flow against the fake issuer, and a shortcut
//! that writes a session row.

#![expect(clippy::panic, reason = "test setup that fails should fail the test")]

use bizkit_core::auth::{cookie, hash_secret, random_secret};
use bizkit_core::ids::{SessionId, UserId};
use bizkit_core::mail::AuthMail;
use bizkit_core::time::UnixMillis;
use http::StatusCode;
use serde_json::json;

use crate::spec_client::{ApiResponse, SpecClient};
use crate::test_app::TestApp;

/// How long a seeded session lasts.
const SEEDED_LIFETIME_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// A browser that signed in.
#[derive(Debug, Clone)]
pub struct SignedIn {
    /// A client sending the session cookie.
    pub client: SpecClient,
    /// The cookie's name: `bizkit_session` on http, `__Host-bizkit_session`
    /// on https.
    pub cookie_name: String,
    /// The cookie's value, the session secret.
    pub cookie_value: String,
    /// Where the callback sent the browser.
    pub location: String,
}

/// The path and query of an absolute or relative URL.
#[must_use]
pub fn path_of(url: &str) -> String {
    match url.split_once("://") {
        Some((_, rest)) => rest
            .find('/')
            .and_then(|at| rest.get(at..))
            .map_or_else(|| "/".to_owned(), str::to_owned),
        None => url.to_owned(),
    }
}

/// The `Location` header of a redirect.
///
/// # Panics
///
/// When the response is not a redirect.
#[must_use]
pub fn location(response: &ApiResponse) -> String {
    response
        .headers
        .get(http::header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_else(|| panic!("no Location in {} {}", response.status, response.text))
        .to_owned()
}

impl TestApp {
    /// Starts a sign-in as `email` and stops at the callback URL, so a test
    /// can replay or change it. Returns the callback path and query.
    ///
    /// # Panics
    ///
    /// When start or the fake issuer does not redirect.
    pub async fn start_sign_in(&self, email: &str, next: Option<&str>) -> String {
        let client = self.client();
        let mut start = format!("/auth/google/start?login_hint={}", encode(email));
        if let Some(next) = next {
            start.push_str("&next=");
            start.push_str(&encode(next));
        }
        let started = client.send_unchecked(http::Method::GET, &start, None).await;
        assert_eq!(started.status, StatusCode::FOUND, "start: {}", started.text);
        let authorize = path_of(&location(&started));
        let approved = client.send_unchecked(http::Method::GET, &authorize, None).await;
        assert_eq!(approved.status, StatusCode::FOUND, "authorize: {}", approved.text);
        path_of(&location(&approved))
    }

    /// Runs the whole sign-in as `email` and returns the browser with its
    /// session. `next` goes to `start`.
    ///
    /// # Panics
    ///
    /// When any step is refused or the callback sets no cookie.
    pub async fn sign_in(&self, email: &str, next: Option<&str>) -> SignedIn {
        let callback = self.start_sign_in(email, next).await;
        let response = self.client().send_unchecked(http::Method::GET, &callback, None).await;
        assert_eq!(response.status, StatusCode::FOUND, "callback: {}", response.text);
        let (cookie_name, cookie_value) = session_cookie(&response)
            .unwrap_or_else(|| panic!("callback set no session cookie: {:?}", response.headers));
        let client = self.client().with_session(&cookie_name, &cookie_value);
        SignedIn { client, cookie_name, cookie_value, location: location(&response) }
    }

    /// Inserts a live session for `user` and returns a client sending it.
    ///
    /// # Panics
    ///
    /// When the insert fails.
    pub async fn seed_session(&self, user: UserId) -> SignedIn {
        let secret = random_secret();
        let now = self.clock_now();
        let mut tx = self.write().await;
        sqlx::query(
            "INSERT INTO sessions (id, user_id, token_hash, created_at, expires_at, last_seen_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(SessionId::new())
        .bind(user)
        .bind(hash_secret(&secret))
        .bind(now)
        .bind(UnixMillis(now.0 + SEEDED_LIFETIME_MS))
        .bind(now)
        .execute(&mut *tx)
        .await
        .unwrap_or_else(|err| panic!("seeding a session: {err}"));
        tx.commit().await.unwrap_or_else(|err| panic!("{err:#}"));
        let secure =
            self.platform().config().public_url.as_ref().is_some_and(|url| url.scheme() == "https");
        let cookie_name = cookie::name(secure).to_owned();
        let client = self.client().with_session(&cookie_name, &secret);
        SignedIn { client, cookie_name, cookie_value: secret, location: String::new() }
    }
}

/// The answer to `POST /auth/email/start` and the cookie it set.
#[derive(Debug, Clone)]
pub struct EmailStarted {
    /// The response.
    pub response: ApiResponse,
    /// The name and value of the start cookie, when the response set one.
    pub cookie: Option<(String, String)>,
}

/// The link token and the code a sign-in mail carries.
///
/// # Panics
///
/// When the mail has no link or no code.
#[must_use]
pub fn mail_key(mail: &AuthMail) -> (String, String) {
    let token = mail
        .text
        .split("token=")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or_else(|| panic!("no link in {:?}", mail.text));
    let code = mail
        .text
        .split_whitespace()
        .find(|word| {
            word.len() == 9
                && word.split_once('-').is_some_and(|(a, b)| a.len() == 4 && b.len() == 4)
        })
        .unwrap_or_else(|| panic!("no code in {:?}", mail.text));
    (token.to_owned(), code.to_owned())
}

impl TestApp {
    /// `POST /auth/email/start` for `email`.
    ///
    /// # Panics
    ///
    /// Never for a set cookie; a missing cookie shows as `None`.
    pub async fn email_start(&self, email: &str, next: Option<&str>) -> EmailStarted {
        self.email_start_with(&self.client(), email, next).await
    }

    /// `POST /auth/email/start` from the browser `client` holds, so a test
    /// can send the cookie an earlier start set.
    ///
    /// # Panics
    ///
    /// Never for a set cookie; a missing cookie shows as `None`.
    pub async fn email_start_with(
        &self,
        client: &SpecClient,
        email: &str,
        next: Option<&str>,
    ) -> EmailStarted {
        let body = next.map_or_else(
            || json!({ "email": email }),
            |next| json!({ "email": email, "next": next }),
        );
        let response =
            client.send_unchecked(http::Method::POST, "/auth/email/start", Some(&body)).await;
        let cookie = response
            .headers
            .get_all(http::header::SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .filter_map(|cookie| cookie.split(';').next())
            .filter_map(|pair| pair.split_once('='))
            .find(|(name, value)| name.ends_with("bizkit_email_sign_in") && !value.is_empty())
            .map(|(name, value)| (name.to_owned(), value.to_owned()));
        EmailStarted { response, cookie }
    }

    /// The newest mail for `to`, after waiting for the sign-in work.
    ///
    /// # Panics
    ///
    /// When no mail arrived.
    pub async fn newest_mail(&self, to: &str) -> AuthMail {
        self.sign_in_work_done().await;
        self.mails(to).pop().unwrap_or_else(|| panic!("no mail for {to}"))
    }

    /// `POST /auth/email/verify` with a link token, sending `cookie` as the
    /// start cookie when given.
    pub async fn email_verify_link(
        &self,
        token: &str,
        cookie: Option<&(String, String)>,
    ) -> ApiResponse {
        let client = cookie
            .map_or_else(|| self.client(), |(name, value)| self.client().with_session(name, value));
        client
            .send_unchecked(
                http::Method::POST,
                "/auth/email/verify",
                Some(&json!({ "token": token })),
            )
            .await
    }

    /// `POST /auth/email/verify` with an address and a typed code.
    pub async fn email_verify_code(&self, email: &str, code: &str) -> ApiResponse {
        self.client()
            .send_unchecked(
                http::Method::POST,
                "/auth/email/verify",
                Some(&json!({ "email": email, "code": code })),
            )
            .await
    }

    /// Signs in as `email` by link: start, read the mail, verify with the
    /// start cookie.
    ///
    /// # Panics
    ///
    /// When any step is refused.
    pub async fn email_sign_in(&self, email: &str, next: Option<&str>) -> SignedIn {
        let started = self.email_start(email, next).await;
        assert_eq!(started.response.status, StatusCode::ACCEPTED, "{}", started.response.text);
        let (token, _) = mail_key(&self.newest_mail(email).await);
        let response = self.email_verify_link(&token, started.cookie.as_ref()).await;
        assert_eq!(response.status, StatusCode::OK, "verify: {}", response.text);
        let (cookie_name, cookie_value) = session_cookie(&response)
            .unwrap_or_else(|| panic!("verify set no session cookie: {:?}", response.headers));
        let client = self.client().with_session(&cookie_name, &cookie_value);
        let location = response["next"].as_str().unwrap_or_default().to_owned();
        SignedIn { client, cookie_name, cookie_value, location }
    }
}

/// The session cookie a response sets, if it sets one with a value.
#[must_use]
pub fn session_cookie(response: &ApiResponse) -> Option<(String, String)> {
    response
        .headers
        .get_all(http::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|cookie| cookie.split(';').next())
        .filter_map(|pair| pair.split_once('='))
        .find(|(name, value)| name.ends_with("bizkit_session") && !value.is_empty())
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
}

/// Percent-encodes a query value.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}
