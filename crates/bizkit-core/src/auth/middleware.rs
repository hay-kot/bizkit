//! Authentication: turns a bearer token or a session cookie into the
//! [`Principal`] the operations read.

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse as _, Response};
use http::header;

use super::{cookie, session, tokens};
use crate::app::Platform;
use crate::error::ApiError;
use crate::ops::{Principal, UserPrincipal};

/// Inserts the caller as a [`Principal`] extension.
///
/// A bearer token beats a cookie, so an agent's call is never taken for the
/// person's browser. A bearer token that doesn't resolve leaves the caller
/// anonymous rather than falling back to the cookie. So does an unknown or
/// expired cookie: operations answer 401 and routes treat the visitor as
/// signed out.
///
/// A session that slid also gets its cookie again with the new lifetime,
/// since the browser would otherwise drop it 30 days after sign-in.
pub(crate) async fn authenticate(
    State(platform): State<Platform>,
    mut request: Request,
    next: Next,
) -> Response {
    let secure = platform.cookie_secure(request.headers());
    let mut refresh = None;
    if let Some(authorization) = request.headers().get(header::AUTHORIZATION) {
        if let Some(secret) = bearer(authorization.to_str().unwrap_or("")) {
            match tokens::resolve(platform.db(), secret, platform.now()).await {
                Ok(Some(token)) => {
                    request.extensions_mut().insert(Principal::Token(token));
                }
                Ok(None) => {}
                Err(err) => return internal(&err),
            }
        }
    } else if let Some(value) = cookie::read(request.headers(), secure) {
        match session::resolve(platform.db(), &value, platform.now()).await {
            Ok(Some(found)) => {
                refresh = found.refreshed_max_age.map(|max_age| (value, max_age));
                request.extensions_mut().insert(Principal::User(UserPrincipal {
                    user_id: found.user_id,
                    email: found.email,
                    session_id: found.id,
                }));
            }
            Ok(None) => {}
            Err(err) => return internal(&err.into()),
        }
    }
    let mut response = next.run(request).await;
    if let Some((value, max_age)) = refresh
        && !sets_session_cookie(&response)
        && let Some(set) = cookie::set(secure, &value, max_age)
    {
        response.headers_mut().append(header::SET_COOKIE, set);
    }
    response
}

/// Whether the handler already set the session cookie. A sign-in does, and
/// the refresh for the old session must not follow it: the browser keeps the
/// last cookie of a name, so the old session would win.
fn sets_session_cookie(response: &Response) -> bool {
    response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .any(|value| {
            [cookie::SECURE_NAME, cookie::PLAIN_NAME]
                .iter()
                .any(|name| value.strip_prefix(name).is_some_and(|rest| rest.starts_with('=')))
        })
}

/// The token in an `Authorization: Bearer <token>` header.
fn bearer(value: &str) -> Option<&str> {
    value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|secret| !secret.is_empty())
}

fn internal(err: &anyhow::Error) -> Response {
    tracing::error!(error = format!("{err:#}"), "resolving the caller");
    ApiError::Internal(anyhow::anyhow!("resolving the caller")).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearer_wants_the_scheme_and_a_value() {
        assert_eq!(bearer("Bearer bk_abc"), Some("bk_abc"), "bearer");
        assert_eq!(bearer("bearer bk_abc"), Some("bk_abc"), "lowercase scheme");
        assert_eq!(bearer("Bearer "), None, "empty");
        assert_eq!(bearer("Basic abc"), None, "other scheme");
        assert_eq!(bearer("bk_abc"), None, "no scheme");
    }
}
