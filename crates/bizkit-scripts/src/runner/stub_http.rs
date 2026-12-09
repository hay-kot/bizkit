//! The HTTP client of a test run: it sends nothing.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use bizkit_core::egress::HttpClient;
use bizkit_core::net::Reach;
use bytes::Bytes;
use http::StatusCode;

use crate::domain::{FetchCall, FetchReply};

/// The longest request body a recorded call keeps.
const MAX_RECORDED_BODY_BYTES: usize = 8 << 10;

#[derive(Debug, Default)]
struct State {
    reply: FetchReply,
    calls: Vec<FetchCall>,
}

/// Records each request and answers with the current canned reply. `reach`
/// is the real client's, so a URL that production would refuse fails the
/// same way in a test.
#[derive(Debug)]
pub(super) struct StubHttp {
    reach: Reach,
    state: Mutex<State>,
}

impl StubHttp {
    pub(super) fn new(reach: Reach) -> Self {
        Self { reach, state: Mutex::default() }
    }

    /// Sets the answer to the next requests.
    pub(super) fn answer_with(&self, reply: FetchReply) {
        self.lock().reply = reply;
    }

    /// The calls since the last time, oldest first.
    pub(super) fn take_calls(&self) -> Vec<FetchCall> {
        std::mem::take(&mut self.lock().calls)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl HttpClient for StubHttp {
    async fn send(&self, req: http::Request<Bytes>) -> anyhow::Result<http::Response<Bytes>> {
        let (parts, body) = req.into_parts();
        let headers: BTreeMap<String, String> = parts
            .headers
            .iter()
            .filter_map(|(name, value)| Some((name.to_string(), value.to_str().ok()?.to_owned())))
            .collect();
        let mut state = self.lock();
        let kept = body.get(..MAX_RECORDED_BODY_BYTES).unwrap_or(&body);
        state.calls.push(FetchCall {
            method: parts.method.to_string(),
            url: parts.uri.to_string(),
            headers,
            body: String::from_utf8_lossy(kept).into_owned(),
        });
        let mut response = http::Response::new(Bytes::from(state.reply.body.clone()));
        *response.status_mut() = StatusCode::from_u16(state.reply.status).unwrap_or(StatusCode::OK);
        drop(state);
        Ok(response)
    }

    fn reach(&self) -> Reach {
        self.reach
    }
}
