//! Open and click tracking for sequence step mail: the pixel and the link
//! redirects that a tracked mail's HTML points at, nested at
//! `/m/mailing/public/t/{token}`. They record only the first open and the
//! first click on the delivery row; no address, user agent or count.
//! Scanners and mail apps that prefetch count too, so opens are approximate.
//!
//! While a workspace has mailing off they record nothing, but links still
//! redirect: a link in mail already sent must keep working, as it would
//! without tracking.

use anyhow::Context as _;
use axum::extract::Path;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse as _, Response};
use axum::routing::get;
use axum::{Extension, Router};
use bizkit_core::Platform;
use url::Url;

use crate::render::Tracker;
use crate::store::{self, TrackedRow};

/// A transparent 1x1 GIF.
const PIXEL: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xff, 0xff, 0xff, 0x21, 0xf9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3b,
];

/// The tracker for a mail with `token`.
pub(crate) fn tracker(platform: &Platform, token: &str) -> anyhow::Result<Tracker> {
    let base = platform
        .base_url()
        .join(&format!("/m/mailing/public/t/{token}/"))
        .context("building the tracking base URL")?;
    Ok(Tracker { base })
}

pub(crate) fn router() -> Router {
    Router::new().route("/t/{token}/open", get(open)).route("/t/{token}/l/{n}", get(click))
}

#[utoipa::path(
    get,
    path = "/t/{token}/open",
    operation_id = "mailing.public.track_open",
    tag = "mailing",
    summary = "Record that a tracked mail was opened",
    description = "The 1x1 pixel of a tracked sequence mail. Records the first open and \
                   answers the image whatever the token, so it says nothing about the token.",
    params(("token" = String, Path, description = "The mail's tracking token")),
    responses(
        (status = 200, description = "The pixel", content_type = "image/gif", body = Vec<u8>),
    )
)]
#[expect(dead_code, reason = "exists for its utoipa docs")]
const fn open_docs() {}

#[utoipa::path(
    get,
    path = "/t/{token}/l/{n}",
    operation_id = "mailing.public.track_click",
    tag = "mailing",
    summary = "Follow a tracked link",
    description = "Records the first click (and open) of a tracked sequence mail and \
                   redirects to the mail's link `n`. Goes only to links the mail was sent with.",
    params(
        ("token" = String, Path, description = "The mail's tracking token"),
        ("n" = String, Path, description = "The link's place in the mail, from 0"),
    ),
    responses(
        (status = 303, description = "To the link's target"),
        (status = 404, description = "The link is unknown", content_type = "text/plain", body = String),
    )
)]
#[expect(dead_code, reason = "exists for its utoipa docs")]
const fn click_docs() {}

/// The docs for the tracking routes, relative to the public nest.
#[derive(utoipa::OpenApi)]
#[openapi(paths(open_docs, click_docs))]
pub(crate) struct TrackDocs;

async fn open(Extension(platform): Extension<Platform>, Path(token): Path<String>) -> Response {
    if let Err(err) = record_open(&platform, &token).await {
        tracing::error!(error = %format!("{err:#}"), "recording an open failed");
    }
    let mut response = (StatusCode::OK, PIXEL).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("image/gif"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn record_open(platform: &Platform, token: &str) -> anyhow::Result<()> {
    let Some(row) = tracked(platform, token).await? else { return Ok(()) };
    if row.opened_at.is_some() || !recording(platform, &row).await? {
        return Ok(());
    }
    let mut tx = platform.db().write().await?;
    store::record_open(&mut *tx, row.workspace_id, row.id, platform.now())
        .await
        .context("recording the open")?;
    tx.commit().await
}

async fn click(
    Extension(platform): Extension<Platform>,
    Path((token, n)): Path<(String, String)>,
) -> Response {
    let Ok(n) = n.parse::<usize>() else { return not_found() };
    match follow(&platform, &token, n).await {
        Ok(Some(target)) => {
            let mut response = StatusCode::SEE_OTHER.into_response();
            let headers = response.headers_mut();
            if let Ok(location) = HeaderValue::from_str(target.as_str()) {
                headers.insert(header::LOCATION, location);
            }
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
            response
        }
        Ok(None) => not_found(),
        Err(err) => {
            tracing::error!(error = %format!("{err:#}"), "following a tracked link failed");
            (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong.").into_response()
        }
    }
}

/// The target of link `n` of the mail with `token`, after recording the
/// click. Only a link the mail was sent with, and only a public web URL,
/// so the route is no open redirect.
async fn follow(platform: &Platform, token: &str, n: usize) -> anyhow::Result<Option<Url>> {
    let Some(row) = tracked(platform, token).await? else { return Ok(None) };
    let links: Vec<String> = match row.track_links.as_deref() {
        Some(json) => serde_json::from_str(json).context("decoding the tracked links")?,
        None => return Ok(None),
    };
    let Some(target) = links.get(n).and_then(|link| Url::parse(link).ok()) else {
        return Ok(None);
    };
    if bizkit_core::net::check_url(&target).is_err() {
        return Ok(None);
    }
    if row.clicked_at.is_none() && recording(platform, &row).await? {
        let mut tx = platform.db().write().await?;
        store::record_click(&mut *tx, row.workspace_id, row.id, platform.now())
            .await
            .context("recording the click")?;
        tx.commit().await?;
    }
    Ok(Some(target))
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "This link is not valid.").into_response()
}

/// The tracked delivery `token` names.
async fn tracked(platform: &Platform, token: &str) -> anyhow::Result<Option<TrackedRow>> {
    store::find_tracked(platform.db().read(), token).await.context("finding the tracked mail")
}

/// Whether hits on `row` count: not while its workspace has mailing off.
async fn recording(platform: &Platform, row: &TrackedRow) -> anyhow::Result<bool> {
    platform.feature_enabled(row.workspace_id, "mailing").await
}
