//! Outbound HTTP to user-supplied URLs, which is what scripts' `ctx.fetch`
//! uses. Reach it through [`crate::Platform::http`].

mod reqwest_http;

use std::fmt;

use async_trait::async_trait;
use bytes::Bytes;

pub use self::reqwest_http::ReqwestHttp;

use crate::net::Reach;

#[cfg(any(test, feature = "test-hooks"))]
mod fake;
#[cfg(any(test, feature = "test-hooks"))]
pub use self::fake::{RecordedRequest, RecordingHttp};

/// Sends outbound HTTP requests to user-supplied URLs. The production
/// client ([`ReqwestHttp`]) reaches public addresses only, follows no
/// redirects, times out after 10 s and reads at most 1 MiB.
#[async_trait]
pub trait HttpClient: Send + Sync + fmt::Debug {
    /// Sends `req` and reads the whole response body, up to the client's cap.
    ///
    /// # Errors
    ///
    /// When the URL is not allowed, the request fails or times out, or the
    /// response is larger than the cap.
    async fn send(&self, req: http::Request<Bytes>) -> anyhow::Result<http::Response<Bytes>>;

    /// Which addresses the client may reach. Callers that screen a URL
    /// before they send it use this, so the screen and the client agree.
    fn reach(&self) -> Reach {
        Reach::PublicOnly
    }
}
