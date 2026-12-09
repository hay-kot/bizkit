//! Submission rows.

use std::collections::{BTreeMap, BTreeSet};

use bizkit_core::db::{Db, ProjectScope};
use bizkit_core::time::UnixMillis;
use futures::TryStreamExt as _;
use sqlx::{SqliteConnection, SqliteExecutor};

use crate::domain::{
    FieldValue, FormId, FormStats, NewSubmission, StatusFilter, Submission, SubmissionId,
    SubmissionStatus,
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

/// Which submissions one page of a list holds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Page {
    pub filter: StatusFilter,
    /// Only submissions older than this one.
    pub before: Option<SubmissionId>,
    pub limit: i64,
}

/// One page of the form's submissions, newest first.
pub(crate) async fn list_submissions(
    db: &Db,
    scope: &ProjectScope,
    form_id: FormId,
    page: Page,
) -> anyhow::Result<Vec<Submission>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let status = page.filter.status().map(SubmissionStatus::as_str);
    let (before, limit) = (page.before, page.limit);
    let rows = sqlx::query_as!(
        Row,
        r#"SELECT id AS "id: SubmissionId", form_id AS "form_id: FormId", status, spam_reason,
                  data, user_agent, referer, created_at AS "created_at: UnixMillis"
           FROM form_submissions
           WHERE workspace_id = ?1 AND project_id = ?2 AND form_id = ?3
             AND (?4 IS NULL OR id < ?4) AND (?5 IS NULL OR status = ?5)
           ORDER BY id DESC LIMIT ?6"#,
        workspace_id,
        project_id,
        form_id,
        before,
        status,
        limit
    )
    .fetch_all(db.read())
    .await?;
    rows.into_iter().map(Row::into_submission).collect()
}

pub(crate) async fn get_submission(
    exec: impl SqliteExecutor<'_>,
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
    .fetch_optional(exec)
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

/// Moves a submission between inbox and spam. Moving it to the inbox clears
/// its spam reason. False when the form has no such submission.
pub(crate) async fn set_status(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    form_id: FormId,
    id: SubmissionId,
    status: SubmissionStatus,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let status = status.as_str();
    let updated = sqlx::query!(
        "UPDATE form_submissions
         SET status = ?1, spam_reason = CASE WHEN ?1 = 'inbox' THEN NULL ELSE spam_reason END
         WHERE workspace_id = ?2 AND project_id = ?3 AND form_id = ?4 AND id = ?5",
        status,
        workspace_id,
        project_id,
        form_id,
        id
    )
    .execute(conn)
    .await?;
    Ok(updated.rows_affected() > 0)
}

/// False when the form has no such submission.
pub(crate) async fn delete_submission(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    form_id: FormId,
    id: SubmissionId,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let deleted = sqlx::query!(
        "DELETE FROM form_submissions
         WHERE workspace_id = ? AND project_id = ? AND form_id = ? AND id = ?",
        workspace_id,
        project_id,
        form_id,
        id
    )
    .execute(conn)
    .await?;
    Ok(deleted.rows_affected() > 0)
}

/// Counts and the newest inbox time of the project's forms, or of one form,
/// from one grouped query that the `form_submissions_counts` index covers.
/// Forms without submissions are absent.
pub(crate) async fn form_stats(
    db: &Db,
    scope: &ProjectScope,
    only: Option<FormId>,
) -> anyhow::Result<BTreeMap<FormId, FormStats>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let rows = sqlx::query!(
        r#"SELECT form_id AS "form_id!: FormId", status AS "status!", COUNT(*) AS "count!: i64",
                  MAX(created_at) AS "newest!: UnixMillis"
           FROM form_submissions
           WHERE workspace_id = ?1 AND project_id = ?2 AND (?3 IS NULL OR form_id = ?3)
           GROUP BY form_id, status"#,
        workspace_id,
        project_id,
        only
    )
    .fetch_all(db.read())
    .await?;
    let mut stats: BTreeMap<FormId, FormStats> = BTreeMap::new();
    for row in rows {
        let entry = stats.entry(row.form_id).or_default();
        match SubmissionStatus::parse(&row.status) {
            Some(SubmissionStatus::Inbox) => {
                entry.counts.inbox = row.count;
                entry.last_inbox_at = Some(row.newest);
            }
            Some(SubmissionStatus::Spam) => entry.counts.spam = row.count,
            None => anyhow::bail!("a stored submission has status {}", row.status),
        }
    }
    Ok(stats)
}

/// The data keys of the form's newest `limit` submissions that match
/// `filter`, each once. Reads the rows one at a time, so memory holds the
/// keys and one row.
pub(crate) async fn data_keys(
    db: &Db,
    scope: &ProjectScope,
    form_id: FormId,
    filter: StatusFilter,
    limit: i64,
) -> anyhow::Result<BTreeSet<String>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let status = filter.status().map(SubmissionStatus::as_str);
    let mut rows = sqlx::query_scalar!(
        r#"SELECT data FROM form_submissions
           WHERE workspace_id = ?1 AND project_id = ?2 AND form_id = ?3
             AND (?4 IS NULL OR status = ?4)
           ORDER BY id DESC LIMIT ?5"#,
        workspace_id,
        project_id,
        form_id,
        status,
        limit
    )
    .fetch(db.read());
    let mut keys = BTreeSet::new();
    while let Some(data) = rows.try_next().await? {
        let row: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&data)?;
        keys.extend(row.into_iter().map(|(key, _)| key));
    }
    Ok(keys)
}
