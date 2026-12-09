//! `POST /f/{public_key}`: stores a submission and tells scripts about it.

use std::time::Duration;

use axum::body::Body;
use axum::http::{HeaderMap, Method, header};
use axum::response::Response;
use axum::routing::post;
use axum::{Extension, Router};
use bizkit_core::error::ErrorBody;
use bizkit_core::{ApiError, Platform, PublicOwner, PublicResolver, PublicTarget};
use futures::future::BoxFuture;
use tower_http::cors::{Any, CorsLayer};
use utoipa::OpenApi;

use super::parse::{self, LIMITS};
use super::respond::{Reply, SubmissionAccepted};
use crate::domain::{FormId, NewSubmission, StoredForm, SubmissionStatus, decide};
use crate::events::SubmissionCreated;
use crate::store;

const HEADER_CHARS: usize = 512;

/// The public router.
pub(crate) fn router() -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::POST])
        .allow_headers([header::CONTENT_TYPE, header::ACCEPT])
        .max_age(Duration::from_hours(1));
    Router::new().route("/{public_key}", post(submit)).layer(cors)
}

/// The docs for the public route, relative to the nest.
#[derive(OpenApi)]
#[openapi(paths(submit_docs), components(schemas(SubmissionAccepted, ErrorBody)))]
pub(crate) struct IngestDocs;

#[utoipa::path(
    post,
    path = "/{public_key}",
    operation_id = "forms.public.submit",
    tag = "forms",
    summary = "Submit a form",
    description = "Takes an `application/x-www-form-urlencoded` or `application/json` body of at most 64 KiB and 100 fields. JSON clients (a JSON body or an `Accept` naming JSON) get JSON; browser form posts get a redirect or an HTML page. A filled `_gotcha` field marks the submission as spam, and the answer is the same as for a real one.",
    params(("public_key" = String, Path, description = "The form's public key")),
    request_body(content(
        (String = "application/x-www-form-urlencoded"),
        (Object = "application/json"),
    )),
    responses(
        (status = 201, description = "Taken (JSON clients)", body = SubmissionAccepted),
        (status = 200, description = "Taken: a thank-you page", content_type = "text/html", body = String),
        (status = 303, description = "Taken: go to the form's redirect URL"),
        (status = 400, description = "The body is malformed, over 64 KiB or over the field limits", content(
            (ErrorBody = "application/json"),
            (String = "text/html"),
        )),
        (status = 404, description = "No enabled form has this key", content(
            (ErrorBody = "application/json"),
            (String = "text/html"),
        )),
    )
)]
#[expect(dead_code, reason = "exists for its utoipa docs")]
const fn submit_docs() {}

/// Finds the enabled form a public key names.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FormKeys;

impl PublicResolver for FormKeys {
    fn resolve<'a>(
        &'a self,
        platform: &'a Platform,
        key: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<Option<PublicTarget>>> {
        Box::pin(async move {
            let found = store::find_by_public_key(platform.db(), key).await?;
            Ok(found.map(|form| PublicTarget {
                workspace_id: form.workspace_id,
                project_id: form.project_id,
                entity_id: form.id.to_string(),
            }))
        })
    }
}

async fn submit(
    Extension(platform): Extension<Platform>,
    Extension(owner): Extension<PublicOwner>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let reply = Reply::of(&headers);
    let request_id =
        headers.get("x-request-id").and_then(|v| v.to_str().ok()).unwrap_or("-").to_owned();
    match take(&platform, &owner, &headers, body).await {
        Ok(form) => reply.accepted(form.redirect_url.as_deref()),
        Err(err) => {
            err.log(&request_id);
            reply.error(err, &headers)
        }
    }
}

async fn take(
    platform: &Platform,
    owner: &PublicOwner,
    headers: &HeaderMap,
    body: Body,
) -> Result<StoredForm, ApiError> {
    let form_id: FormId = owner
        .entity_id
        .parse()
        .map_err(|_| ApiError::Internal(anyhow::anyhow!("a public owner with a bad form ID")))?;
    let form = store::get_form(platform.db(), &owner.scope, form_id)
        .await?
        .filter(|form| form.enabled)
        .ok_or(ApiError::NotFound)?;
    let content_type = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok());
    let kind = parse::body_kind(content_type).map_err(|err| bad_request(&err))?;
    let bytes = axum::body::to_bytes(body, LIMITS.body_bytes)
        .await
        .map_err(|_| bad_request(&parse::ParseError::TooLarge))?;
    let raw = parse::parse(kind, &bytes).map_err(|err| bad_request(&err))?;
    let decision = decide(raw.0);
    let new = NewSubmission {
        status: decision.status,
        spam_reason: decision.spam_reason,
        data: decision.data,
        user_agent: header_text(headers, header::USER_AGENT),
        referer: header_text(headers, header::REFERER),
    };
    store_submission(platform, owner, &form, &new).await?;
    Ok(form)
}

/// Inserts the submission and, for the inbox, publishes the event in the
/// same transaction, so a stored submission is never missed by its scripts.
async fn store_submission(
    platform: &Platform,
    owner: &PublicOwner,
    form: &StoredForm,
    new: &NewSubmission,
) -> Result<(), ApiError> {
    let mut tx = platform.db().write().await?;
    let id = store::insert_submission(&mut tx, &owner.scope, form.id, new, platform.now()).await?;
    if new.status == SubmissionStatus::Inbox {
        let event = SubmissionCreated { scope: owner.scope, form_id: form.id, submission_id: id };
        platform.bus().publish(&mut tx, &event).await?;
    }
    tx.commit().await?;
    Ok(())
}

fn bad_request(err: &parse::ParseError) -> ApiError {
    ApiError::BadRequest(err.to_string())
}

fn header_text(headers: &HeaderMap, name: header::HeaderName) -> Option<String> {
    let value = headers.get(name)?.to_str().ok()?;
    Some(value.chars().take(HEADER_CHARS).collect())
}
