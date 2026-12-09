//! `GET /m/forms/workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}/export.csv`:
//! a form's submissions as a streamed CSV download.

use std::io;

use axum::body::{Body, Bytes};
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse as _, Response};
use axum::routing::get;
use axum::{Extension, Router};
use bizkit_core::db::ProjectScope;
use bizkit_core::error::ErrorBody;
use bizkit_core::ops::{Level, PathIds, Principal, authorize_project_route};
use bizkit_core::{ApiError, Platform};
use futures::stream::try_unfold;
use serde::Deserialize;
use utoipa::OpenApi;

use crate::domain::export::{self, Budget, MAX_BYTES, MAX_ROWS};
use crate::domain::{FormId, StatusFilter, SubmissionId};
use crate::module::FEATURE;
use crate::store;

/// Rows read from the database per step of the stream.
const PAGE: usize = 200;

const ROUTE: &str = "/workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}/export.csv";

/// The router nested at `/m/forms`.
pub(crate) fn router() -> Router {
    Router::new().route(ROUTE, get(export_csv))
}

/// The docs for the route, relative to the nest.
#[derive(OpenApi)]
#[openapi(paths(export_docs), components(schemas(ErrorBody)))]
pub(crate) struct DownloadDocs;

#[utoipa::path(
    get,
    path = "/workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}/export.csv",
    operation_id = "forms.submissions.export",
    tag = "forms",
    summary = "Export a form's submissions as CSV",
    description = "Needs read access to the project, through a session or a token. Streams `text/csv; charset=utf-8` as an attachment, newest submission first, at most 50,000 rows and 8 MiB. An export over a limit ends at the last whole row that fits, without a marker. The columns are `id`, `created_at`, `status`, the form's field names in definition order, then the sorted names of other keys in the data. A cell that starts with `=`, `+`, `-`, `@`, a tab or a carriage return gets a leading `'` so spreadsheets do not run it as a formula. Several values of one field join with `; `.",
    params(
        ("workspace_id" = String, Path, description = "The workspace"),
        ("project_id" = String, Path, description = "The project"),
        ("form_id" = String, Path, description = "The form"),
        ("status" = Option<StatusFilter>, Query, description = "`inbox` (default), `spam` or `all`"),
    ),
    responses(
        (status = 200, description = "The CSV", content_type = "text/csv", body = String),
        (status = 400, description = "An unknown status", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "The token or role cannot read, or the forms feature is off", body = ErrorBody),
        (status = 404, description = "No such workspace, project or form for this caller", body = ErrorBody),
    )
)]
#[expect(dead_code, reason = "exists for its utoipa docs")]
const fn export_docs() {}

#[derive(Debug, Deserialize)]
struct ExportQuery {
    status: Option<StatusFilter>,
}

async fn export_csv(
    Extension(platform): Extension<Platform>,
    principal: Option<Extension<Principal>>,
    Path((workspace_id, project_id, form_id)): Path<(String, String, String)>,
    query: Result<Query<ExportQuery>, QueryRejection>,
) -> Response {
    let principal = principal.map(|Extension(principal)| principal);
    let ids = PathIds { workspace_id: &workspace_id, project_id: &project_id };
    let result = match authorize_project_route(
        platform.access(),
        FEATURE,
        Level::Read,
        principal.as_ref(),
        ids,
    )
    .await
    {
        Ok(scope) => start(&platform, scope, &form_id, query).await,
        Err(err) => Err(err),
    };
    result.unwrap_or_else(|err| {
        err.log("-");
        err.into_response()
    })
}

async fn start(
    platform: &Platform,
    scope: ProjectScope,
    form_id: &str,
    query: Result<Query<ExportQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    let form_id: FormId = form_id.parse().map_err(|_| ApiError::NotFound)?;
    let Query(ExportQuery { status }) =
        query.map_err(|_| ApiError::BadRequest("status must be inbox, spam or all".to_owned()))?;
    let filter = status.unwrap_or_default();
    let db = platform.db();
    let form = store::get_form(db, &scope, form_id).await?.ok_or(ApiError::NotFound)?;
    let keys = store::data_keys(db, &scope, form_id, filter, to_i64(MAX_ROWS)).await?;
    let columns = export::columns(&form.fields, keys);
    let date: String =
        platform.now().to_rfc3339().map_or_default(|time| time.chars().take(10).collect());
    let which = filter.status().map_or("all", |kept| kept.as_str());
    let filename = format!("{}-{which}-{date}.csv", export::slug(&form.name));
    let body = Body::from_stream(stream(platform.clone(), scope, form_id, filter, columns));
    let mut response = Response::new(body);
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/csv; charset=utf-8"));
    let disposition = format!("attachment; filename=\"{filename}\"");
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&disposition)
            .map_err(|err| ApiError::Internal(anyhow::anyhow!("a bad export filename: {err}")))?,
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    Ok(response)
}

struct Cursor {
    platform: Platform,
    scope: ProjectScope,
    form_id: FormId,
    filter: StatusFilter,
    columns: Vec<String>,
    header: Option<String>,
    before: Option<SubmissionId>,
    budget: Budget,
    done: bool,
}

/// The CSV in chunks of one page of rows, so a large export never sits in
/// memory whole.
fn stream(
    platform: Platform,
    scope: ProjectScope,
    form_id: FormId,
    filter: StatusFilter,
    columns: Vec<String>,
) -> impl futures::Stream<Item = io::Result<Bytes>> {
    let first_line = export::header(&columns);
    let mut budget = Budget::new(MAX_ROWS, MAX_BYTES);
    // The header always fits: it is far under the byte limit.
    budget.take(first_line.len());
    let cursor = Cursor {
        platform,
        scope,
        form_id,
        filter,
        columns,
        header: Some(first_line),
        before: None,
        budget,
        done: false,
    };
    try_unfold(cursor, |mut cursor| async move {
        if let Some(line) = cursor.header.take() {
            return Ok(Some((Bytes::from(line), cursor)));
        }
        if cursor.done {
            return Ok(None);
        }
        let wanted =
            store::Page { filter: cursor.filter, before: cursor.before, limit: to_i64(PAGE) };
        let page =
            store::list_submissions(cursor.platform.db(), &cursor.scope, cursor.form_id, wanted)
                .await
                .map_err(|err| {
                    tracing::error!(
                        error = format!("{err:#}"),
                        "reading submissions for an export"
                    );
                    io::Error::other("reading submissions failed")
                })?;
        cursor.done = page.len() < PAGE;
        let mut chunk = String::new();
        for submission in &page {
            let line = export::row(&cursor.columns, submission);
            if !cursor.budget.take_row() || !cursor.budget.take(line.len()) {
                cursor.done = true;
                break;
            }
            chunk.push_str(&line);
            cursor.before = Some(submission.id);
        }
        if chunk.is_empty() { Ok(None) } else { Ok(Some((Bytes::from(chunk), cursor))) }
    })
}

fn to_i64(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}
