//! Submission rows.

use std::collections::BTreeMap;

use bizkit_core::db::{Db, ProjectScope};
use bizkit_core::time::UnixMillis;
use sqlx::SqliteConnection;

use crate::domain::{
    FieldValue, FormId, NewSubmission, Submission, SubmissionId, SubmissionStatus,
};

struct Row {
    id: SubmissionId,
    form_id: FormId,
    status: String,
    spam_reason: Option<String>,
    data: String,
    user_agent: Option<String>,
    referer: Option<String>,
    created_at: UnixMillis,
}

impl Row {
    fn into_submission(self) -> anyhow::Result<Submission> {
        let status = SubmissionStatus::parse(&self.status)
            .ok_or_else(|| anyhow::anyhow!("a stored submission has status {}", self.status))?;
        let data: BTreeMap<String, FieldValue> = serde_json::from_str(&self.data)?;
        Ok(Submission {
            id: self.id,
            form_id: self.form_id,
            status,
            spam_reason: self.spam_reason,
            data,
            user_agent: self.user_agent,
            referer: self.referer,
            created_at: self.created_at,
        })
    }
}

pub(crate) async fn insert_submission(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    form_id: FormId,
    new: &NewSubmission,
    now: UnixMillis,
) -> anyhow::Result<SubmissionId> {
    let id = SubmissionId::new();
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let status = new.status.as_str();
    let data = serde_json::to_string(&new.data)?;
    sqlx::query!(
        "INSERT INTO form_submissions (id, workspace_id, project_id, form_id, status, spam_reason,
                                       data, user_agent, referer, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        workspace_id,
        project_id,
        form_id,
        status,
        new.spam_reason,
        data,
        new.user_agent,
        new.referer,
        now
    )
    .execute(conn)
    .await?;
    Ok(id)
}

/// The form's submissions newest first: `limit` of them older than `before`.
pub(crate) async fn list_submissions(
    db: &Db,
    scope: &ProjectScope,
    form_id: FormId,
    before: Option<SubmissionId>,
    limit: i64,
) -> anyhow::Result<Vec<Submission>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let rows = sqlx::query_as!(
        Row,
        r#"SELECT id AS "id: SubmissionId", form_id AS "form_id: FormId", status, spam_reason,
                  data, user_agent, referer, created_at AS "created_at: UnixMillis"
           FROM form_submissions
           WHERE workspace_id = ?1 AND project_id = ?2 AND form_id = ?3
             AND (?4 IS NULL OR id < ?4)
           ORDER BY id DESC LIMIT ?5"#,
        workspace_id,
        project_id,
        form_id,
        before,
        limit
    )
    .fetch_all(db.read())
    .await?;
    rows.into_iter().map(Row::into_submission).collect()
}

pub(crate) async fn get_submission(
    db: &Db,
    scope: &ProjectScope,
    form_id: FormId,
    id: SubmissionId,
) -> anyhow::Result<Option<Submission>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let row = sqlx::query_as!(
        Row,
        r#"SELECT id AS "id: SubmissionId", form_id AS "form_id: FormId", status, spam_reason,
                  data, user_agent, referer, created_at AS "created_at: UnixMillis"
           FROM form_submissions
           WHERE workspace_id = ? AND project_id = ? AND form_id = ? AND id = ?"#,
        workspace_id,
        project_id,
        form_id,
        id
    )
    .fetch_optional(db.read())
    .await?;
    row.map(Row::into_submission).transpose()
}

/// How many spam rows the form stored since `since`.
pub(crate) async fn count_recent_spam(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    form_id: FormId,
    since: UnixMillis,
) -> sqlx::Result<i64> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!: i64" FROM form_submissions
           WHERE workspace_id = ? AND project_id = ? AND form_id = ? AND status = 'spam'
             AND created_at >= ?"#,
        workspace_id,
        project_id,
        form_id,
        since
    )
    .fetch_one(conn)
    .await
}
