//! Sign-in with Google, sessions, API tokens and the checks that identify a
//! caller.

pub mod cookie;
mod csrf;
pub mod email;
mod email_auth;
mod email_keys;
mod email_routes;
#[cfg(feature = "test-hooks")]
pub mod fake_issuer;
mod flows;
mod identity;
mod middleware;
mod next;
mod oidc;
mod oidc_http;
mod ops_me;
mod ops_tokens;
pub mod policies;
mod request;
pub(crate) mod routes;
mod secret;
mod session;
mod sweep;
mod token;
mod tokens;
mod users;

pub(crate) use self::csrf::cross_origin_guard;
pub(crate) use self::email_auth::EmailAuth;
pub use self::identity::{Identity, SignInFailure};
pub(crate) use self::middleware::authenticate;
pub use self::next::sanitize_next;
pub(crate) use self::oidc::Oidc;
pub use self::oidc_http::{OidcHttp, OidcHttpError, ReqwestOidc};
pub(crate) use self::ops_me::{MeGet, SessionsList, SessionsRevoke, SignOut};
pub(crate) use self::ops_tokens::{TokensCreate, TokensList, TokensRevoke, TokensSelf};
pub use self::secret::{hash_secret, random_secret};
pub(crate) use self::sweep::AuthSweep;
pub use self::token::{API_TOKEN_PREFIX, NewToken, TokenExpiry};
