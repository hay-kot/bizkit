use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use bytes::Bytes;
use http::{HeaderMap, Method, StatusCode};

use super::HttpClient;

/// A request [`RecordingHttp`] saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedRequest {
    /// The HTTP method.
    pub method: Method,
    /// The full URL.
    pub url: String,
    /// The request headers.
    pub headers: HeaderMap,
    /// The request body.
    pub body: Bytes,
}

#[derive(Debug, Default)]
struct State {
    requests: Vec<RecordedRequest>,
    replies: VecDeque<anyhow::Result<(StatusCode, Bytes)>>,
}

/// An HTTP client that sends nothing: it records each request and answers
/// from a queue, `200` with an empty body once the queue is empty.
#[derive(Debug, Default)]
pub struct RecordingHttp {
    state: Mutex<State>,
}

impl RecordingHttp {
    /// A client with no queued replies.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues the answer to the next unanswered request.
    pub fn reply(&self, status: StatusCode, body: impl Into<Bytes>) {
        self.lock().replies.push_back(Ok((status, body.into())));
    }

    /// Queues a failure as the answer to the next unanswered request.
    pub fn fail(&self, message: &str) {
        self.lock().replies.push_back(Err(anyhow::anyhow!(message.to_owned())));
    }

    /// The requests seen so far, oldest first.
    #[must_use]
    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.lock().requests.clone()
    }

    fn record(&self, request: RecordedRequest) -> anyhow::Result<(StatusCode, Bytes)> {
        let mut state = self.lock();
        state.requests.push(request);
        state.replies.pop_front().unwrap_or(Ok((StatusCode::OK, Bytes::new())))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl HttpClient for RecordingHttp {
    async fn send(&self, req: http::Request<Bytes>) -> anyhow::Result<http::Response<Bytes>> {
        let (parts, request_body) = req.into_parts();
        let reply = self.record(RecordedRequest {
            method: parts.method,
            url: parts.uri.to_string(),
            headers: parts.headers,
            body: request_body,
        });
        let (status, body) = reply?;
        let mut resp = http::Response::new(body);
        *resp.status_mut() = status;
        Ok(resp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn records_requests_and_answers_from_the_queue() {
        let http = RecordingHttp::new();
        http.reply(StatusCode::CREATED, "made");
        http.fail("boom");
        let post = http::Request::post("https://example.com/a").body(Bytes::from("x")).unwrap();
        let resp = http.send(post).await.unwrap();
        assert_eq!((resp.status(), resp.body().as_ref()), (StatusCode::CREATED, &b"made"[..]));
        let second = http::Request::get("https://example.com/b").body(Bytes::new()).unwrap();
        assert!(http.send(second).await.is_err(), "queued failure");
        let third = http::Request::get("https://example.com/c").body(Bytes::new()).unwrap();
        assert_eq!(http.send(third).await.unwrap().status(), StatusCode::OK, "empty queue");
        let urls: Vec<_> = http.requests().into_iter().map(|r| r.url).collect();
        assert_eq!(
            urls,
            ["https://example.com/a", "https://example.com/b", "https://example.com/c"]
        );
    }
}
