//! `GET /f/{public_key}/challenge`: the ALTCHA challenge a form with the
//! `challenge` bot check asks the widget to solve.

use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use bizkit_core::{ApiError, Platform, PublicOwner};
use rand::RngExt as _;

use crate::domain::altcha::{self, ChallengeSettings};
use crate::domain::{BotCheck, FormId, StoredForm};
use crate::store;

/// The settings of a form's challenges, or an error when the form has no
/// key to sign with.
pub(super) fn settings(form: &StoredForm) -> Result<ChallengeSettings<'_>, ApiError> {
    let key = form.challenge_key.as_deref().ok_or_else(|| {
        ApiError::Internal(anyhow::anyhow!("form {} has no challenge key", form.id))
    })?;
    Ok(ChallengeSettings {
        form_id: form.id,
        key,
        max_number: altcha::MAX_NUMBER,
        min_fill_ms: form.min_fill_ms,
    })
}

pub(super) async fn challenge(
    Extension(platform): Extension<Platform>,
    Extension(owner): Extension<PublicOwner>,
) -> Response {
    issue(&platform, &owner).await.unwrap_or_else(IntoResponse::into_response)
}

async fn issue(platform: &Platform, owner: &PublicOwner) -> Result<Response, ApiError> {
    let form_id: FormId = owner
        .entity_id
        .parse()
        .map_err(|_| ApiError::Internal(anyhow::anyhow!("a public owner with a bad form ID")))?;
    let form = store::get_form(platform.db(), &owner.scope, form_id)
        .await?
        .filter(|form| form.enabled && form.bot_check == BotCheck::Challenge)
        .ok_or(ApiError::NotFound)?;
    let random = (rand::rng().random::<[u8; 16]>(), rand::rng().random::<u32>());
    let challenge = altcha::issue(settings(&form)?, platform.now(), random);
    let mut response = Json(challenge).into_response();
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}
