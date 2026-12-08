//! Google as a relying party: authorization URLs, code exchange and ID
//! token verification, on `openidconnect`.

use std::sync::Arc;

use anyhow::{Context as _, anyhow};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use openidconnect::JsonWebKeySet;
use openidconnect::core::{CoreAuthenticationFlow, CoreClient, CoreProviderMetadata};
use openidconnect::{
    AuthorizationCode, ClientId, ClientSecret, CsrfToken, EndpointMaybeSet, EndpointNotSet,
    EndpointSet, IssuerUrl, JsonWebKey as _, Nonce, PkceCodeChallenge, PkceCodeVerifier,
    RedirectUrl, Scope, TokenResponse as _,
};
use tokio::sync::Mutex;
use url::Url;

use super::identity::Identity;
use super::oidc_http::{Adapter, OidcHttp};
use super::secret::random_secret;
use crate::config::GoogleConfig;
use crate::time::UnixMillis;

/// How soon the key set may be fetched again after an unknown `kid`.
const JWKS_REFETCH_MS: i64 = 60_000;

/// The client `from_provider_metadata` builds: the authorization endpoint is
/// set, and discovery may or may not have supplied the token endpoint.
type GoogleClient = CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

/// What `begin` hands back: where to send the browser, and what to keep for
/// the callback.
#[derive(Debug)]
pub(crate) struct Authorization {
    pub(crate) url: Url,
    pub(crate) state: String,
    pub(crate) nonce: String,
    pub(crate) pkce_verifier: String,
}

#[derive(Debug)]
struct Cached {
    metadata: CoreProviderMetadata,
    jwks_loaded_at: UnixMillis,
}

/// Google as a relying party. Discovery and the key set load on the first
/// sign-in and stay cached.
#[derive(Debug)]
pub(crate) struct Oidc {
    client_id: ClientId,
    client_secret: ClientSecret,
    issuer: IssuerUrl,
    redirect_uri: RedirectUrl,
    hd_hint: String,
    domains: Vec<String>,
    http: Arc<dyn OidcHttp>,
    cache: Mutex<Option<Cached>>,
}

impl Oidc {
    /// # Errors
    ///
    /// When the issuer or the redirect URI is not a URL.
    pub(crate) fn new(
        google: &GoogleConfig,
        client_secret: String,
        redirect_uri: &Url,
        http: Arc<dyn OidcHttp>,
    ) -> anyhow::Result<Self> {
        let domains = google.domains();
        // Google only hints at one domain at a time; `*` means any Workspace domain.
        let hd_hint = match domains.as_slice() {
            [only] => only.clone(),
            _ => "*".to_owned(),
        };
        Ok(Self {
            client_id: ClientId::new(google.client_id.clone()),
            client_secret: ClientSecret::new(client_secret),
            issuer: IssuerUrl::new(google.issuer.clone()).context("auth.google.issuer")?,
            redirect_uri: RedirectUrl::new(redirect_uri.to_string()).context("redirect URI")?,
            hd_hint,
            domains,
            http,
            cache: Mutex::new(None),
        })
    }

    /// The lowercase domains an account's `hd` must be one of.
    pub(crate) fn allowed_domains(&self) -> &[String] {
        &self.domains
    }

    /// Builds the authorization request: PKCE S256, a fresh state and nonce,
    /// the `hd` hint and an optional `login_hint`.
    pub(crate) async fn begin(
        &self,
        now: UnixMillis,
        login_hint: Option<&str>,
    ) -> anyhow::Result<Authorization> {
        let client = self.client(self.metadata(now).await?);
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let (state, nonce) = (random_secret(), random_secret());
        let (state_token, nonce_token) = (state.clone(), nonce.clone());
        let mut request = client
            .authorize_url(
                CoreAuthenticationFlow::AuthorizationCode,
                move || CsrfToken::new(state_token),
                move || Nonce::new(nonce_token),
            )
            .add_scope(Scope::new("email".to_owned()))
            .add_scope(Scope::new("profile".to_owned()))
            .set_pkce_challenge(challenge)
            .add_extra_param("hd", &self.hd_hint);
        if let Some(hint) = login_hint {
            request = request.add_extra_param("login_hint", hint);
        }
        let (url, _, _) = request.url();
        Ok(Authorization { url, state, nonce, pkce_verifier: verifier.secret().clone() })
    }

    /// Exchanges the code and verifies the ID token: signature against the
    /// key set, `iss`, `aud`, `exp` and the nonce.
    pub(crate) async fn complete(
        &self,
        now: UnixMillis,
        code: &str,
        nonce: &str,
        pkce_verifier: &str,
    ) -> anyhow::Result<Identity> {
        let call = Adapter(self.http.as_ref());
        let exchanger = self.client(self.metadata(now).await?);
        let response = exchanger
            .exchange_code(AuthorizationCode::new(code.to_owned()))
            .context("building the token request")?
            .set_pkce_verifier(PkceCodeVerifier::new(pkce_verifier.to_owned()))
            .request_async(&call)
            .await
            .context("exchanging the code")?;
        let id_token = response.id_token().ok_or_else(|| anyhow!("no ID token in the response"))?;
        let raw = id_token.to_string();

        let metadata = self.metadata_knowing(header_kid(&raw).as_deref(), now).await?;
        let verifier_client = self.client(metadata);
        let claims = id_token
            .claims(&verifier_client.id_token_verifier(), &Nonce::new(nonce.to_owned()))
            .context("verifying the ID token")?;
        Ok(Identity {
            sub: claims.subject().as_str().to_owned(),
            email: claims.email().map_or_else(String::new, |email| email.as_str().to_owned()),
            email_verified: claims.email_verified().unwrap_or(false),
            name: claims
                .name()
                .and_then(|name| name.get(None))
                .map(|name| name.as_str().to_owned()),
            picture: claims
                .picture()
                .and_then(|picture| picture.get(None))
                .map(|picture| picture.as_str().to_owned()),
            hd: payload_hd(&raw),
        })
    }

    fn client(&self, metadata: CoreProviderMetadata) -> GoogleClient {
        CoreClient::from_provider_metadata(
            metadata,
            self.client_id.clone(),
            Some(self.client_secret.clone()),
        )
        .set_redirect_uri(self.redirect_uri.clone())
    }

    /// The cached provider metadata, discovered on first use.
    async fn metadata(&self, now: UnixMillis) -> anyhow::Result<CoreProviderMetadata> {
        let mut cache = self.cache.lock().await;
        if let Some(cached) = cache.as_ref() {
            return Ok(cached.metadata.clone());
        }
        let call = Adapter(self.http.as_ref());
        let metadata = CoreProviderMetadata::discover_async(self.issuer.clone(), &call)
            .await
            .context("discovering the provider")?;
        *cache = Some(Cached { metadata: metadata.clone(), jwks_loaded_at: now });
        drop(cache);
        Ok(metadata)
    }

    /// The cached metadata, with the key set fetched again first when it
    /// lacks `kid` and the last fetch is over a minute old. That is how a key
    /// rotation reaches a running server without letting a forged `kid` make
    /// the server fetch on every request.
    async fn metadata_knowing(
        &self,
        kid: Option<&str>,
        now: UnixMillis,
    ) -> anyhow::Result<CoreProviderMetadata> {
        let mut cache = self.cache.lock().await;
        let cached = cache.as_mut().ok_or_else(|| anyhow!("provider metadata is not loaded"))?;
        let known = kid.is_none_or(|kid| {
            cached
                .metadata
                .jwks()
                .keys()
                .iter()
                .any(|key| key.key_id().is_some_and(|id| id.as_str() == kid))
        });
        if !known && now.0.saturating_sub(cached.jwks_loaded_at.0) >= JWKS_REFETCH_MS {
            let call = Adapter(self.http.as_ref());
            let jwks = JsonWebKeySet::fetch_async(cached.metadata.jwks_uri(), &call)
                .await
                .context("fetching the key set")?;
            cached.metadata = cached.metadata.clone().set_jwks(jwks);
            cached.jwks_loaded_at = now;
        }
        let metadata = cached.metadata.clone();
        drop(cache);
        Ok(metadata)
    }
}

/// The `kid` in the JWT header, if the token has one.
fn header_kid(jwt: &str) -> Option<String> {
    let header: serde_json::Value = decode_segment(jwt, 0)?;
    header.get("kid")?.as_str().map(ToOwned::to_owned)
}

/// The `hd` claim of a token whose signature was already verified.
fn payload_hd(jwt: &str) -> Option<String> {
    let payload: serde_json::Value = decode_segment(jwt, 1)?;
    payload.get("hd")?.as_str().map(ToOwned::to_owned)
}

fn decode_segment(jwt: &str, index: usize) -> Option<serde_json::Value> {
    let segment = jwt.split('.').nth(index)?;
    let bytes = URL_SAFE_NO_PAD.decode(segment).ok()?;
    serde_json::from_slice(&bytes).ok()
}
