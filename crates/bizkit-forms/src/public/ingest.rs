//! `POST /f/{public_key}`: runs the decision pipeline, stores the submission
//! and tells scripts about it.

use std::collections::BTreeMap;
use std::time::Duration;

use axum::body::Body;
use axum::http::{HeaderMap, Method, header};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Router};
use bizkit_core::contacts::ContactCaptured;
use bizkit_core::error::ErrorBody;
use bizkit_core::hooks::{HookResult, HookTarget};
use bizkit_core::records::SourceRef;
use bizkit_core::validate::FieldErrors;
use bizkit_core::{ApiError, Platform, PublicOwner, PublicResolver, PublicTarget};
use futures::future::BoxFuture;
use tower_http::cors::{Any, CorsLayer};
use utoipa::OpenApi;

use super::challenge::{challenge, settings};
use super::parse::{self, LIMITS};
use super::respond::{Reply, SubmissionAccepted, SubmissionInvalid};
use crate::domain::altcha::Challenge;
use crate::domain::verdict::{self, Verdict};
use crate::domain::{
    BotCheck, Decision, FormId, NewSubmission, StoredForm, Submission, SubmissionStatus, decide,
    find_contact, screen,
};
use crate::events::{SubmissionCreated, record_captured};
use crate::hooks::{FORM, PRE_VALIDATE, pre_validate_input};
use crate::store;

const HEADER_CHARS: usize = 512;
/// Spam rows stored per form per hour. Past it, spam is answered like
/// success and dropped, so a flood can't fill the disk.
pub(crate) const SPAM_STORED_PER_HOUR: i64 = 200;

/// How a taken request ended.
enum Outcome {
    /// Stored, or dropped as spam over the cap. Answer like success.
    Taken(StoredForm),
    /// Failed field validation or a script's reject.
    Invalid(FieldErrors),
}

/// The public router.
pub(crate) fn router() -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::POST])
        .allow_headers([header::CONTENT_TYPE, header::ACCEPT])
        .max_age(Duration::from_hours(1));
    Router::new()
        .route("/{public_key}", post(submit))
        .route("/{public_key}/challenge", get(challenge))
        .layer(cors)
}

/// The docs for the public route, relative to the nest.
#[derive(OpenApi)]
#[openapi(
    paths(submit_docs, challenge_docs),
    components(schemas(SubmissionAccepted, SubmissionInvalid, Challenge, ErrorBody))
)]
pub(crate) struct IngestDocs;

#[utoipa::path(
    post,
    path = "/{public_key}",
    operation_id = "forms.public.submit",
    tag = "forms",
    summary = "Submit a form",
    description = "Takes an `application/x-www-form-urlencoded` or `application/json` body of at most 64 KiB and 100 fields. JSON clients (a JSON body or an `Accept` naming JSON) get JSON; browser form posts get a redirect or an HTML page. Spam answers like a real submission: a filled `_gotcha` field, a missing, wrong, replayed or too fast ALTCHA proof, or a `forms.pre_validate` script that says spam. Field errors, and a script's reject, answer 422 with `{ok: false, errors: {field: message}}` for JSON clients and an HTML page for browsers.",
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
        (status = 422, description = "The fields failed validation", content(
            (SubmissionInvalid = "application/json"),
            (String = "text/html"),
        )),
    )
)]
#[expect(dead_code, reason = "exists for its utoipa docs")]
const fn submit_docs() {}

#[utoipa::path(
    get,
    path = "/{public_key}/challenge",
    operation_id = "forms.public.challenge",
    tag = "forms",
    summary = "Get an ALTCHA challenge for a form",
    description = "An ALTCHA v1 challenge, valid for one hour and for one submission. Point the widget's `challengeurl` at this route. Only forms with the `challenge` bot check serve it.",
    params(("public_key" = String, Path, description = "The form's public key")),
    responses(
        (status = 200, description = "A challenge", body = Challenge),
        (status = 404, description = "No enabled challenge form has this key", body = ErrorBody),
    )
)]
#[expect(dead_code, reason = "exists for its utoipa docs")]
const fn challenge_docs() {}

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
        Ok(Outcome::Taken(form)) => reply.accepted(form.redirect_url.as_deref()),
        Ok(Outcome::Invalid(errors)) => reply.invalid(&errors, &headers),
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
) -> Result<Outcome, ApiError> {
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
    let challenge = match form.bot_check {
        BotCheck::Honeypot => None,
        BotCheck::Challenge => Some(settings(&form)?),
    };
    let screened = screen(&raw.0, challenge, platform.now());
    let verdict = if screened.is_clean() {
        run_pre_validate(platform, owner, &form, &raw.0).await
    } else {
        Verdict::Accept
    };
    let decision = match decide(raw.0, &form.fields, screened, verdict) {
        Ok(decision) => decision,
        Err(errors) => return Ok(Outcome::Invalid(errors)),
    };
    store_submission(platform, owner, &form, decision, headers).await?;
    Ok(Outcome::Taken(form))
}

/// The pre-validate script's verdict. No script, a failed run and a verdict
/// the output check refused all count as accept: the point fails open.
async fn run_pre_validate(
    platform: &Platform,
    owner: &PublicOwner,
    form: &StoredForm,
    raw: &BTreeMap<String, Vec<String>>,
) -> Verdict {
    let target = HookTarget { scope: owner.scope, entity: form.id.to_string() };
    let input = pre_validate_input(form, owner.scope.project_id(), raw);
    match platform.call_sync_hook(PRE_VALIDATE.id, target, &input).await {
        HookResult::Returned(value) => verdict::decode(&value).unwrap_or(Verdict::Accept),
        HookResult::Continue | HookResult::Rejected { .. } => Verdict::Accept,
    }
}

/// Records the challenge, applies the spam cap, inserts the submission and,
/// for the inbox, publishes the event in the same transaction, so a stored
/// submission is never missed by its scripts.
async fn store_submission(
    platform: &Platform,
    owner: &PublicOwner,
    form: &StoredForm,
    mut decision: Decision,
    headers: &HeaderMap,
) -> Result<(), ApiError> {
    let now = platform.now();
    let mut tx = platform.db().write().await?;
    if let Some(proof) = &decision.proof
        && !store::use_challenge(&mut tx, &owner.scope, form.id, proof, now).await?
    {
        decision.mark_replayed();
    }
    if decision.status == SubmissionStatus::Spam {
        let since = now.minus(Duration::from_hours(1));
        let recent = store::count_recent_spam(&mut tx, &owner.scope, form.id, since).await?;
        if recent >= SPAM_STORED_PER_HOUR {
            tracing::warn!(form_id = %form.id, "spam cap reached; dropping spam");
            tx.commit().await?;
            return Ok(());
        }
    }
    let new = NewSubmission {
        status: decision.status,
        spam_reason: decision.spam_reason,
        data: decision.data,
        user_agent: header_text(headers, header::USER_AGENT),
        referer: header_text(headers, header::REFERER),
    };
    let id = store::insert_submission(&mut tx, &owner.scope, form.id, &new, now).await?;
    if new.status == SubmissionStatus::Inbox {
        let event = SubmissionCreated { scope: owner.scope, form_id: form.id, submission_id: id };
        platform.bus().publish(&mut tx, &event).await?;
        if let Some(contact) = find_contact(&form.fields, &new.data) {
            let captured = ContactCaptured {
                scope: owner.scope,
                email: contact.email,
                name: contact.name,
                source: SourceRef { kind: FORM.id.to_owned(), id: form.id.to_string() },
            };
            platform.bus().publish(&mut tx, &captured).await?;
        }
        let stored = Submission {
            id,
            form_id: form.id,
            status: new.status,
            spam_reason: new.spam_reason.clone(),
            data: new.data.clone(),
            user_agent: new.user_agent.clone(),
            referer: new.referer.clone(),
            created_at: now,
        };
        platform.bus().publish(&mut tx, &record_captured(&owner.scope, &stored)).await?;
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
