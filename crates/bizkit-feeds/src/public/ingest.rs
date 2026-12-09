//! Takes a delivery: checks it, then stores it as the feed's next event.

use std::collections::BTreeMap;

use axum::body::Body;
use axum::extract::RawQuery;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse as _, Response};
use axum::routing::post;
use axum::{Extension, Json, Router};
use bizkit_core::error::ErrorBody;
use bizkit_core::{ApiError, Platform, PublicOwner};
use serde::Serialize;
use utoipa::{OpenApi, ToSchema};

use crate::domain::{EventId, FeedId, NewEvent, captured_headers, content_type_of};
use crate::store::{self, Appended};

/// The public router, nested at `/in`.
pub(crate) fn router() -> Router {
    Router::new().route("/{public_key}", post(ingest))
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
    description = "Verifies the delivery with the feed's verifier, then stores the method, query, headers and body. `Authorization` and `Cookie` are never stored. A delivery the feed already holds, by the sender's event ID, answers 200 and is not stored again.",
    params(("public_key" = String, Path, description = "The key in the feed's ingest URL")),
    request_body(content((String = "*/*")), description = "Any body, up to the feed's size limit"),
    responses(
        (status = 200, description = "Stored, or already stored", body = Ack),
        (status = 401, description = "The verifier rejected the delivery; nothing is stored", body = Ack),
        (status = 404, description = "No enabled feed has this key", body = ErrorBody),
        (status = 405, description = "Only POST is accepted"),
        (status = 413, description = "The body is over the feed's size limit", body = Ack),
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
    RawQuery(query): RawQuery,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let request_id =
        headers.get("x-request-id").and_then(|v| v.to_str().ok()).unwrap_or("-").to_owned();
    match take(&platform, &owner, query.as_deref(), &headers, body).await {
        Ok(()) => Json(Ack { ok: true }).into_response(),
        Err(Refused::TooLarge) => {
            (StatusCode::PAYLOAD_TOO_LARGE, Json(Ack { ok: false })).into_response()
        }
        Err(Refused::Unverified) => {
            (StatusCode::UNAUTHORIZED, Json(Ack { ok: false })).into_response()
        }
        Err(Refused::Api(err)) => {
            err.log(&request_id);
            err.into_response()
        }
    }
}

async fn take(
    platform: &Platform,
    owner: &PublicOwner,
    query: Option<&str>,
    headers: &HeaderMap,
    body: Body,
) -> Result<(), Refused> {
    let scope = &owner.scope;
    let feed_id: FeedId = owner.entity_id.parse().map_err(|_| ApiError::NotFound)?;
    let feed = store::get_feed(platform.db().read(), scope, feed_id)
        .await?
        .filter(|feed| feed.enabled)
        .ok_or(ApiError::NotFound)?;
    let max = usize::try_from(feed.max_body_bytes).unwrap_or(usize::MAX);
    let body = axum::body::to_bytes(body, max).await.map_err(|_| Refused::TooLarge)?;

    let opened = if feed.verifier.needs_secrets() {
        platform.secrets().open_all(scope).await.map_err(ApiError::Internal)?.values
    } else {
        BTreeMap::new()
    };
    let secrets: BTreeMap<&str, &str> =
        opened.iter().map(|(name, value)| (name.as_str(), value.expose())).collect();
    let verified_by =
        feed.verifier.verify(headers, &body, &secrets, platform.now()).map_err(|reason| {
            tracing::debug!(feed = %feed.id, ?reason, "delivery rejected by the verifier");
            Refused::Unverified
        })?;

    let provider_event_id =
        feed.event_id_from.as_ref().and_then(|source| source.extract(headers, &body));
    let kept_headers = captured_headers(headers);
    let content_type = content_type_of(headers);
    let event = NewEvent {
        id: EventId::new(),
        received_at: platform.now(),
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
        Appended::Stored(_) => tx.commit().await.map_err(ApiError::Internal)?,
        // Nothing changed; dropping the transaction rolls it back.
        Appended::Duplicate => {}
        Appended::FeedGone => return Err(ApiError::NotFound.into()),
    }
    Ok(())
}
