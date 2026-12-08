//! The HTTP client the sign-in flow calls out with. A trait object on the
//! platform, so tests can answer from an in-process issuer.

use std::fmt;
use std::time::Duration;

use futures::future::BoxFuture;

/// The longest response body the client reads. Discovery documents, key sets
/// and token responses are a few KiB.
const MAX_BODY: usize = 1024 * 1024;

const TIMEOUT: Duration = Duration::from_secs(10);

/// A failed call to the provider.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct OidcHttpError(pub String);

/// Sends one HTTP request and returns the whole response, whatever its status.
pub trait OidcHttp: Send + Sync + fmt::Debug + 'static {
    /// Performs the request.
    ///
    /// # Errors
    ///
    /// When the request can't be sent or the response can't be read.
    fn call(
        &self,
        request: http::Request<Vec<u8>>,
    ) -> BoxFuture<'_, Result<http::Response<Vec<u8>>, OidcHttpError>>;
}

/// The production client. It refuses redirects, because a provider that
/// redirects a discovery or token request could aim it at an internal host.
#[derive(Debug, Clone)]
pub struct ReqwestOidc {
    client: reqwest::Client,
}

impl ReqwestOidc {
    /// A client with a 10 s timeout and no redirects.
    ///
    /// # Errors
    ///
    /// When the TLS backend fails to initialize.
    pub fn new() -> anyhow::Result<Self> {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(TIMEOUT)
            .build()?;
        Ok(Self { client })
    }
}

impl OidcHttp for ReqwestOidc {
    fn call(
        &self,
        request: http::Request<Vec<u8>>,
    ) -> BoxFuture<'_, Result<http::Response<Vec<u8>>, OidcHttpError>> {
        Box::pin(async move {
            let request = reqwest::Request::try_from(request).map_err(error)?;
            let mut response = self.client.execute(request).await.map_err(error)?;
            let mut builder = http::Response::builder().status(response.status());
            if let Some(headers) = builder.headers_mut() {
                headers.extend(std::mem::take(response.headers_mut()));
            }
            let mut body = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(error)? {
                if body.len() + chunk.len() > MAX_BODY {
                    return Err(OidcHttpError(format!("response is over {MAX_BODY} bytes")));
                }
                body.extend_from_slice(&chunk);
            }
            builder.body(body).map_err(error)
        })
    }
}

fn error(err: impl fmt::Display) -> OidcHttpError {
    OidcHttpError(err.to_string())
}
/// Lends an [`OidcHttp`] to `openidconnect`. A closure would not do: the
/// future it returns borrows the client, which a closure can't say for every
/// lifetime at once.
pub(crate) struct Adapter<'a>(pub(crate) &'a dyn OidcHttp);

impl<'c> openidconnect::AsyncHttpClient<'c> for Adapter<'_> {
    type Error = OidcHttpError;
    type Future = BoxFuture<'c, Result<http::Response<Vec<u8>>, OidcHttpError>>;

    fn call(&'c self, request: http::Request<Vec<u8>>) -> Self::Future {
        self.0.call(request)
    }
}
