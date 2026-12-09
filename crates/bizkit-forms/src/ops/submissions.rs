//! Read a form's submissions.

use bizkit_core::ApiError;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, NoContent, OpCtx, Operation, Success};
use bizkit_core::validate::{FieldErrors, Validate};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::domain::{FormId, StatusFilter, Submission, SubmissionId, SubmissionStatus};
use crate::events::record_captured;
use crate::store;

const DEFAULT_LIMIT: u32 = 50;
const MAX_LIMIT: u32 = 100;

/// A page of submissions.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct SubmissionList {
    /// Newest first.
    pub items: Vec<Submission>,
    /// Pass as `before` for the next page. Absent on the last page.
    pub next_before: Option<SubmissionId>,
}

/// The input of `forms.submissions.list`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListSubmissions {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The form.
    pub form_id: FormId,
    /// Which submissions to list: `inbox`, `spam` or `all`. `inbox` when
    /// left out.
    pub status: Option<StatusFilter>,
    /// Only submissions older than this one: the `next_before` of the
    /// previous page.
    pub before: Option<SubmissionId>,
    /// How many to return, 1 to 100. 50 when left out.
    pub limit: Option<u32>,
}

impl Validate for ListSubmissions {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if self.limit.is_some_and(|limit| limit == 0 || limit > MAX_LIMIT) {
            errors.add("limit", format!("must be 1 to {MAX_LIMIT}"));
        }
        errors.into_result()
    }
}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}/submissions`
pub(crate) struct SubmissionsList;

impl Operation for SubmissionsList {
    type Input = ListSubmissions;
    type Output = SubmissionList;
    const ID: &'static str = "forms.submissions.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}/submissions";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str =
        "List a form's submissions, newest first. Inbox only unless `status` says otherwise";
    const TAGS: &'static [&'static str] = &["forms"];

    async fn call(&self, cx: OpCtx, input: ListSubmissions) -> Result<SubmissionList, ApiError> {
        let scope = cx.project_scope()?;
        let db = cx.platform().db();
        if store::get_form(db, scope, input.form_id).await?.is_none() {
            return Err(ApiError::NotFound);
        }
        let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
        // One more than asked tells whether another page follows.
        let filter = input.status.unwrap_or_default();
        let page = store::Page { filter, before: input.before, limit: i64::from(limit) + 1 };
        let mut items = store::list_submissions(db, scope, input.form_id, page).await?;
        let more = items.len() > usize::try_from(limit).unwrap_or(usize::MAX);
        if more {
            items.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        }
        let next_before = if more { items.last().map(|item| item.id) } else { None };
        Ok(SubmissionList { items, next_before })
    }
}

/// The input of `forms.submissions.get`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[expect(clippy::struct_field_names, reason = "the fields are path params")]
pub(crate) struct SubmissionPath {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The form.
    pub form_id: FormId,
    /// The submission.
    pub submission_id: SubmissionId,
}

impl Validate for SubmissionPath {}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}/submissions/{submission_id}`
pub(crate) struct SubmissionsGet;

impl Operation for SubmissionsGet {
    type Input = SubmissionPath;
    type Output = Submission;
    const ID: &'static str = "forms.submissions.get";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}/submissions/{submission_id}";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "Get one submission";
    const TAGS: &'static [&'static str] = &["forms"];

    async fn call(&self, cx: OpCtx, input: SubmissionPath) -> Result<Submission, ApiError> {
        store::get_submission(
            cx.platform().db().read(),
            cx.project_scope()?,
            input.form_id,
            input.submission_id,
        )
        .await?
        .ok_or(ApiError::NotFound)
    }
}

/// The input of `forms.submissions.update`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UpdateSubmission {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The form.
    pub form_id: FormId,
    /// The submission.
    pub submission_id: SubmissionId,
    /// `spam` marks the submission as spam. `inbox` moves it back and clears
    /// its spam reason. A move to the inbox does not publish
    /// `forms.submission_created` or capture a contact afterwards: only a
    /// submission that arrives in the inbox does. It does release the
    /// submission to the feeds that mirror the form.
    pub status: SubmissionStatus,
}

impl Validate for UpdateSubmission {}

/// `PATCH /workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}/submissions/{submission_id}`
pub(crate) struct SubmissionsUpdate;

impl Operation for SubmissionsUpdate {
    type Input = UpdateSubmission;
    type Output = Submission;
    const ID: &'static str = "forms.submissions.update";
    const METHOD: Method = Method::Patch;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}/submissions/{submission_id}";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Mark a submission as spam or move it to the inbox";
    const TAGS: &'static [&'static str] = &["forms"];

    async fn call(&self, cx: OpCtx, input: UpdateSubmission) -> Result<Submission, ApiError> {
        let scope = cx.project_scope()?;
        let mut tx = cx.write().await?;
        let before = store::get_submission(&mut *tx, scope, input.form_id, input.submission_id)
            .await?
            .ok_or(ApiError::NotFound)?;
        store::set_status(&mut tx, scope, input.form_id, input.submission_id, input.status).await?;
        let moved = store::get_submission(&mut *tx, scope, input.form_id, input.submission_id)
            .await?
            .ok_or(ApiError::NotFound)?;
        // Only a record that leaves spam is new to subscribers. Feeds drop a
        // repeat by record ID, but the job would still run.
        if before.status == SubmissionStatus::Spam && moved.status == SubmissionStatus::Inbox {
            cx.platform().bus().publish(&mut tx, &record_captured(scope, &moved)).await?;
        }
        tx.commit().await?;
        Ok(moved)
    }
}

/// `DELETE /workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}/submissions/{submission_id}`
pub(crate) struct SubmissionsDelete;

impl Operation for SubmissionsDelete {
    type Input = SubmissionPath;
    type Output = NoContent;
    const ID: &'static str = "forms.submissions.delete";
    const METHOD: Method = Method::Delete;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}/submissions/{submission_id}";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Delete one submission";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["forms"];

    async fn call(&self, cx: OpCtx, input: SubmissionPath) -> Result<NoContent, ApiError> {
        let mut tx = cx.write().await?;
        let found = store::delete_submission(
            &mut tx,
            cx.project_scope()?,
            input.form_id,
            input.submission_id,
        )
        .await?;
        tx.commit().await?;
        if found { Ok(NoContent) } else { Err(ApiError::NotFound) }
    }
}
