//! Takes a delivery: checks it, then stores it as the feed's next event.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse as _, Response};
use axum::routing::post;
use axum::{Extension, Json, Router};
use bizkit_core::error::ErrorBody;
use bizkit_core::limit::Limiter;
use bizkit_core::{ApiError, Platform, PublicOwner};
use serde::Serialize;
use serde_json::Value;
use utoipa::{OpenApi, ToSchema};

use super::delivery::Delivery;
use super::script_verify::{self, Decision};
use crate::domain::{
    EventId, FeedId, INGEST_BURST, INGEST_REFILL, NewEvent, NewRejection, Preset, Verifier,
    cap_reason, captured_headers, content_type_of,
};
use crate::events::EventReceived;
use crate::hub::Hub;
use crate::retention;
use crate::store::{self, Appended};

/// The public router, nested at `/in`.
pub(crate) fn router(hub: Arc<Hub>) -> Router {
    let state = Arc::new(IngestState { limiter: Limiter::new(INGEST_BURST, INGEST_REFILL), hub });
    Router::new().route("/{public_key}", post(ingest)).layer(Extension(state))
}

/// What ingest shares between deliveries.
struct IngestState {
    limiter: Limiter,
    hub: Arc<Hub>,
}

/// The answer to a delivery. It never echoes request data.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct Ack {
    /// True when the feed took the delivery, or already had it.
    pub ok: bool,
}

#[utoipa::path(
    post,
    path = "/{public_key}",
    operation_id = "feeds.public.ingest",
    tag = "feeds",
    summary = "Send a delivery to a feed",
    description = "Verifies the delivery with the feed's verifier, then stores the method, query, headers and body. `Authorization` and `Cookie` are never stored. A delivery the feed already holds, by the sender's event ID, answers 200 and is not stored again. A feed with the `discord` preset answers a verified PING with `{\"type\":1}` and does not store it. Each feed takes a burst of 120 deliveries and 60 a minute after that.",
    params(("public_key" = String, Path, description = "The key in the feed's ingest URL")),
    request_body(content((String = "*/*")), description = "Any body, up to the feed's size limit"),
    responses(
        (status = 200, description = "Stored, or already stored", body = Ack),
        (status = 401, description = "The verifier rejected the delivery; nothing is stored", body = Ack),
        (status = 404, description = "No enabled feed has this key", body = ErrorBody),
        (status = 405, description = "Only POST is accepted"),
        (status = 413, description = "The body is over the feed's size limit", body = Ack),
        (status = 429, description = "The feed's rate limit is spent; `Retry-After` says when to try again", body = ErrorBody),
        (status = 503, description = "The verifier script failed or is missing; the delivery is refused so the sender retries", body = Ack),
    )
)]
#[expect(dead_code, reason = "exists for its utoipa docs")]
const fn ingest_docs() {}

/// The docs for the public route, relative to the nest.
#[derive(OpenApi)]
#[openapi(paths(ingest_docs), components(schemas(Ack, ErrorBody)))]
pub(crate) struct IngestDocs;

/// Why a delivery wasn't stored.
#[derive(Debug)]
enum Refused {
    TooLarge,
    Unverified,
    /// A closed hook failed: the sender should retry.
    Unavailable,
    Api(ApiError),
}

impl<E: Into<ApiError>> From<E> for Refused {
    fn from(err: E) -> Self {
        Self::Api(err.into())
    }
}

async fn ingest(
    Extension(platform): Extension<Platform>,
    Extension(owner): Extension<PublicOwner>,
    Extension(state): Extension<Arc<IngestState>>,
    request: Request,
) -> Response {
    let (parts, body) = request.into_parts();
    let request_id =
        parts.headers.get("x-request-id").and_then(|v| v.to_str().ok()).unwrap_or("-").to_owned();
    match take(&platform, &state, &owner, &parts, body).await {
        Ok(Taken::Stored) => Json(Ack { ok: true }).into_response(),
        Ok(Taken::Handshake(reply)) => Json(reply).into_response(),
        Err(Refused::TooLarge) => {
            (StatusCode::PAYLOAD_TOO_LARGE, Json(Ack { ok: false })).into_response()
        }
        Err(Refused::Unverified) => {
            (StatusCode::UNAUTHORIZED, Json(Ack { ok: false })).into_response()
        }
        Err(Refused::Unavailable) => {
            (StatusCode::SERVICE_UNAVAILABLE, Json(Ack { ok: false })).into_response()
        }
        Err(Refused::Api(err)) => {
            err.log(&request_id);
            err.into_response()
        }
    }
}

/// What a taken delivery turned into.
enum Taken {
    Stored,
    /// A verified provider handshake, answered and not stored.
    Handshake(Value),
}

async fn take(
    platform: &Platform,
    state: &IngestState,
    owner: &PublicOwner,
    parts: &Parts,
    body: Body,
) -> Result<Taken, Refused> {
    let (query, headers) = (parts.uri.query(), &parts.headers);
    let scope = &owner.scope;
    let feed_id: FeedId = owner.entity_id.parse().map_err(|_| ApiError::NotFound)?;
    let feed = store::get_feed(platform.db().read(), scope, feed_id)
        .await?
        .filter(|feed| feed.enabled)
        .ok_or(ApiError::NotFound)?;
    // Before the body is read, so a flood costs a lookup and nothing more.
    state
        .limiter
        .allow(&feed.id.to_string(), platform.now())
        .map_err(|retry_after_secs| ApiError::RateLimited { retry_after_secs })?;
    let max = usize::try_from(feed.max_body_bytes).unwrap_or(usize::MAX);
    let body = axum::body::to_bytes(body, max).await.map_err(|_| Refused::TooLarge)?;

    let delivery = Delivery { platform, scope, feed: &feed, query, headers, body: &body };
    let (verified_by, script_event_id) = verify(&delivery).await?;
    if let Some(reply) = feed
        .verifier
        .preset()
        .and_then(Preset::handshake)
        .and_then(|handshake| handshake.answer(&body))
    {
        return Ok(Taken::Handshake(reply));
    }

    let provider_event_id = script_event_id
        .or_else(|| feed.event_id_from.as_ref().and_then(|source| source.extract(headers, &body)));
    let kept_headers = captured_headers(headers);
    let content_type = content_type_of(headers);
    let event = NewEvent {
        id: EventId::new(),
        received_at: platform.now(),
        origin: "http",
        method: "POST",
        query: query.filter(|query| !query.is_empty()),
        headers: &kept_headers,
        content_type: content_type.as_deref(),
        body: &body,
        provider_event_id: provider_event_id.as_deref(),
        verified_by: &verified_by,
    };
    let mut tx = platform.db().write().await.map_err(ApiError::Internal)?;
    match store::append_event(&mut tx, scope, feed.id, &event).await? {
        Appended::Stored(seq) => {
            if let Some(keep) = feed.retention_count {
                store::prune_by_count(&mut tx, scope, feed.id, seq, keep).await?;
            }
            if let Some(cutoff) = retention::expiry_due(&state.hub, &feed, platform.now()) {
                store::prune_by_age(&mut tx, scope, feed.id, cutoff).await?;
            }
            let published = EventReceived { scope: *scope, feed_id: feed.id, seq };
            platform.bus().publish(&mut tx, &published).await.map_err(ApiError::Internal)?;
            tx.commit().await.map_err(ApiError::Internal)?;
            // After the commit, so a woken reader finds the event.
            state.hub.notify(feed.id);
        }
        // Nothing changed; dropping the transaction rolls it back.
        Appended::Duplicate => {}
        Appended::FeedGone => return Err(ApiError::NotFound.into()),
    }
    Ok(Taken::Stored)
}

/// Checks the delivery with the feed's verifier. Returns what vouched for it
/// and, for a script, the event ID the script gave. A refusal is recorded
/// before it is returned.
async fn verify(delivery: &Delivery<'_>) -> Result<(String, Option<String>), Refused> {
    let Delivery { platform, scope, feed, headers, body, .. } = *delivery;
    if matches!(feed.verifier, Verifier::Script) {
        return match script_verify::decide(delivery).await {
            Decision::Accepted { event_id } => Ok(("script".to_owned(), event_id)),
            Decision::Rejected(reason) => Err(refuse(delivery, &reason, Refused::Unverified).await),
            Decision::Failed(reason) => Err(refuse(delivery, &reason, Refused::Unavailable).await),
        };
    }
    let opened = if feed.verifier.needs_secrets() {
        platform.secrets().open_all(scope).await.map_err(ApiError::Internal)?.values
    } else {
        BTreeMap::new()
    };
    let secrets: BTreeMap<&str, &str> =
        opened.iter().map(|(name, value)| (name.as_str(), value.expose())).collect();
    match feed.verifier.verify(headers, body, &secrets, platform.now()) {
        Ok(verified_by) => Ok((verified_by, None)),
        Err(rejection) => {
            tracing::debug!(feed = %feed.id, ?rejection, "delivery rejected by the verifier");
            Err(refuse(delivery, rejection.reason(), Refused::Unverified).await)
        }
    }
}

/// Records why a delivery was refused, then gives back `refusal`. A failed
/// write is logged: the sender still gets the right answer.
async fn refuse(delivery: &Delivery<'_>, reason: &str, refusal: Refused) -> Refused {
    let Delivery { platform, scope, feed, headers, .. } = *delivery;
    let kept = captured_headers(headers);
    let reason = cap_reason(reason);
    let rejection = NewRejection { at: platform.now(), reason: &reason, headers: &kept };
    let written = async {
        let mut tx = platform.db().write().await?;
        store::record_rejection(&mut tx, scope, feed.id, &rejection).await?;
        tx.commit().await?;
        anyhow::Ok(())
    }
    .await;
    if let Err(err) = written {
        tracing::warn!(feed = %feed.id, "recording a rejection: {err:#}");
    }
    refusal
}
