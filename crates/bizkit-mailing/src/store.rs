//! The mailing tables. Every query filters on `workspace_id`, except the
//! token lookups for the public pages: a link carries only its token, and
//! later queries use the workspace of the row it returns.

use bizkit_core::conversions::GoalReached;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::time::UnixMillis;
use sqlx::SqliteExecutor;

use crate::api::{BroadcastId, ContactId, DeliveryId, EnrollmentId, ListId, SequenceId, StepId};

/// A `mailing_lists` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListRow {
    pub(crate) id: ListId,
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) project_id: ProjectId,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    pub(crate) double_opt_in: bool,
    pub(crate) footer: Option<String>,
    pub(crate) created_at: UnixMillis,
    pub(crate) updated_at: UnixMillis,
    /// Whether the public archive is on.
    pub(crate) archive: bool,
    /// The unguessable key the archive URL names.
    pub(crate) archive_key: String,
}

/// A `mailing_contacts` row. `tags` and `attributes` stay JSON text and
/// `status` stored text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ContactRow {
    pub(crate) id: ContactId,
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) list_id: ListId,
    pub(crate) email: String,
    pub(crate) name: Option<String>,
    pub(crate) tags: String,
    pub(crate) attributes: String,
    pub(crate) status: String,
    pub(crate) source: String,
    pub(crate) confirm_token: Option<String>,
    pub(crate) confirm_sent_at: Option<UnixMillis>,
    pub(crate) unsubscribe_token: String,
    pub(crate) subscribed_at: Option<UnixMillis>,
    pub(crate) unsubscribed_at: Option<UnixMillis>,
    pub(crate) created_at: UnixMillis,
    pub(crate) updated_at: UnixMillis,
}

/// A `mailing_broadcasts` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BroadcastRow {
    pub(crate) id: BroadcastId,
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) list_id: ListId,
    pub(crate) subject: String,
    pub(crate) body_md: String,
    /// A JSON [`crate::api::Segment`].
    pub(crate) segment: String,
    pub(crate) status: String,
    pub(crate) recipients: i64,
    pub(crate) sent_at: Option<UnixMillis>,
    pub(crate) created_at: UnixMillis,
    pub(crate) updated_at: UnixMillis,
    pub(crate) send_at: Option<UnixMillis>,
    pub(crate) paused_at: Option<UnixMillis>,
    pub(crate) pause_reason: Option<String>,
    pub(crate) failures_in_row: i64,
    /// Shown in the list's public archive once sent.
    pub(crate) archived: bool,
}

/// A `mailing_deliveries` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeliveryRow {
    pub(crate) id: DeliveryId,
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) list_id: ListId,
    pub(crate) contact_id: Option<ContactId>,
    pub(crate) kind: String,
    pub(crate) broadcast_id: Option<BroadcastId>,
    pub(crate) enrollment_id: Option<EnrollmentId>,
    pub(crate) step_id: Option<StepId>,
    pub(crate) to_email: String,
    pub(crate) subject: String,
    pub(crate) status: String,
    pub(crate) error: Option<String>,
    pub(crate) attempts: i64,
    pub(crate) resends: i64,
    pub(crate) created_at: UnixMillis,
    pub(crate) sent_at: Option<UnixMillis>,
    pub(crate) provider_id: Option<String>,
    pub(crate) event: Option<String>,
    pub(crate) event_at: Option<UnixMillis>,
    /// Set when the mail went out tracked; the pixel and redirects name it.
    pub(crate) track_token: Option<String>,
    /// The original link URLs of a tracked mail's HTML, as a JSON array.
    pub(crate) track_links: Option<String>,
    pub(crate) opened_at: Option<UnixMillis>,
    pub(crate) clicked_at: Option<UnixMillis>,
}

/// A `mailing_sequences` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SequenceRow {
    pub(crate) id: SequenceId,
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) list_id: ListId,
    pub(crate) name: String,
    pub(crate) trigger: String,
    pub(crate) enabled: bool,
    pub(crate) tracking: bool,
    /// The analytics goal whose conversions count, as `analytics.goal` names it.
    pub(crate) goal_id: Option<String>,
    pub(crate) goal_window_days: i64,
    pub(crate) created_at: UnixMillis,
    pub(crate) updated_at: UnixMillis,
}

/// A `mailing_steps` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StepRow {
    pub(crate) id: StepId,
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) sequence_id: SequenceId,
    pub(crate) position: i64,
    pub(crate) delay_hours: i64,
    pub(crate) subject: String,
    pub(crate) body_md: String,
}

/// A `mailing_enrollments` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EnrollmentRow {
    pub(crate) id: EnrollmentId,
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) sequence_id: SequenceId,
    pub(crate) contact_id: ContactId,
    pub(crate) status: String,
    pub(crate) next_run_at: Option<UnixMillis>,
    pub(crate) created_at: UnixMillis,
    pub(crate) updated_at: UnixMillis,
}

/// An enrollment with its contact's address and the steps it reached, for
/// the enrollment list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EnrollmentView {
    pub(crate) id: EnrollmentId,
    pub(crate) sequence_id: SequenceId,
    pub(crate) contact_id: ContactId,
    pub(crate) email: String,
    pub(crate) status: String,
    pub(crate) steps_done: i64,
    pub(crate) next_run_at: Option<UnixMillis>,
    /// When it converted on the sequence's current goal.
    pub(crate) converted_at: Option<UnixMillis>,
    pub(crate) created_at: UnixMillis,
    pub(crate) updated_at: UnixMillis,
}

/// The filters of the enrollment list.
#[derive(Debug, Clone, Default)]
pub(crate) struct EnrollmentFilter<'a> {
    pub(crate) status: Option<&'a str>,
    pub(crate) before: Option<EnrollmentId>,
    /// Only runs that converted on the sequence's current goal.
    pub(crate) converted: bool,
}

/// Enrollments of a sequence by stored status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EnrollmentCounts {
    pub(crate) active: i64,
    pub(crate) completed: i64,
    pub(crate) exited: i64,
    pub(crate) unsubscribed: i64,
}

/// Contacts of a list by stored status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Counts {
    pub(crate) pending: i64,
    pub(crate) subscribed: i64,
    pub(crate) unsubscribed: i64,
}

/// The filters of the contact list.
#[derive(Debug, Clone, Default)]
pub(crate) struct ContactFilter<'a> {
    pub(crate) status: Option<&'a str>,
    pub(crate) tag: Option<&'a str>,
    pub(crate) q: Option<&'a str>,
    pub(crate) before: Option<ContactId>,
}

/// The filters of the delivery list. Test sends are always left out.
#[derive(Debug, Clone, Default)]
pub(crate) struct DeliveryFilter<'a> {
    pub(crate) broadcast_id: Option<BroadcastId>,
    pub(crate) contact_id: Option<ContactId>,
    pub(crate) sequence_id: Option<SequenceId>,
    pub(crate) status: Option<&'a str>,
    pub(crate) before: Option<DeliveryId>,
}

fn json_text<T: serde::Serialize>(value: &T) -> sqlx::Result<String> {
    serde_json::to_string(value).map_err(|err| sqlx::Error::Encode(Box::new(err)))
}

// ---------------------------------------------------------------- lists

pub(crate) async fn insert_list(exec: impl SqliteExecutor<'_>, row: &ListRow) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO mailing_lists (id, workspace_id, project_id, name, description,
                                    double_opt_in, footer, created_at, updated_at, archive,
                                    archive_key)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        row.id,
        row.workspace_id,
        row.project_id,
        row.name,
        row.description,
        row.double_opt_in,
        row.footer,
        row.created_at,
        row.updated_at,
        row.archive,
        row.archive_key,
    )
    .execute(exec)
    .await?;
    Ok(())
}

/// Writes every settings column of `row`, matched by workspace and ID.
pub(crate) async fn update_list(exec: impl SqliteExecutor<'_>, row: &ListRow) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE mailing_lists SET name = ?, description = ?, double_opt_in = ?, footer = ?,
                                  updated_at = ?, archive = ?
         WHERE workspace_id = ? AND id = ?",
        row.name,
        row.description,
        row.double_opt_in,
        row.footer,
        row.updated_at,
        row.archive,
        row.workspace_id,
        row.id,
    )
    .execute(exec)
    .await?;
    Ok(())
}

pub(crate) async fn find_list(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: ListId,
) -> sqlx::Result<Option<ListRow>> {
    sqlx::query_as!(
        ListRow,
        r#"SELECT id AS "id: ListId", workspace_id AS "workspace_id: WorkspaceId",
                  project_id AS "project_id: ProjectId", name, description,
                  double_opt_in AS "double_opt_in: bool", footer,
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis",
                  archive AS "archive: bool", archive_key
           FROM mailing_lists WHERE workspace_id = ? AND id = ?"#,
        workspace_id,
        id,
    )
    .fetch_optional(exec)
    .await
}

/// Lists of the workspace by name, only `project_id`'s when given.
pub(crate) async fn list_lists(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    project_id: Option<ProjectId>,
) -> sqlx::Result<Vec<ListRow>> {
    sqlx::query_as!(
        ListRow,
        r#"SELECT id AS "id: ListId", workspace_id AS "workspace_id: WorkspaceId",
                  project_id AS "project_id: ProjectId", name, description,
                  double_opt_in AS "double_opt_in: bool", footer,
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis",
                  archive AS "archive: bool", archive_key
           FROM mailing_lists WHERE workspace_id = ?1 AND (?2 IS NULL OR project_id = ?2)
           ORDER BY name, id"#,
        workspace_id,
        project_id,
    )
    .fetch_all(exec)
    .await
}

/// The project's lists that `form_id` feeds.
pub(crate) async fn lists_for_form(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    project_id: ProjectId,
    form_id: &str,
) -> sqlx::Result<Vec<ListRow>> {
    sqlx::query_as!(
        ListRow,
        r#"SELECT l.id AS "id: ListId", l.workspace_id AS "workspace_id: WorkspaceId",
                  l.project_id AS "project_id: ProjectId", l.name, l.description,
                  l.double_opt_in AS "double_opt_in: bool", l.footer,
                  l.created_at AS "created_at: UnixMillis", l.updated_at AS "updated_at: UnixMillis",
                  l.archive AS "archive: bool", l.archive_key
           FROM mailing_lists l
           JOIN mailing_list_forms f ON f.list_id = l.id AND f.workspace_id = l.workspace_id
           WHERE l.workspace_id = ? AND l.project_id = ? AND f.form_id = ?
           ORDER BY l.name, l.id"#,
        workspace_id,
        project_id,
        form_id,
    )
    .fetch_all(exec)
    .await
}

pub(crate) async fn delete_list(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: ListId,
) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        "DELETE FROM mailing_lists WHERE workspace_id = ? AND id = ?",
        workspace_id,
        id
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// `(list, form)` links of the workspace's lists among `list_ids`.
pub(crate) async fn list_forms(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    list_ids: &[ListId],
) -> sqlx::Result<Vec<(ListId, String)>> {
    let ids = json_text(&list_ids)?;
    let rows = sqlx::query!(
        r#"SELECT list_id AS "list_id: ListId", form_id FROM mailing_list_forms
           WHERE workspace_id = ? AND list_id IN (SELECT value FROM json_each(?))
           ORDER BY list_id, form_id"#,
        workspace_id,
        ids,
    )
    .fetch_all(exec)
    .await?;
    Ok(rows.into_iter().map(|r| (r.list_id, r.form_id)).collect())
}

/// Replaces the list's form links with `form_ids`.
pub(crate) async fn set_list_forms(
    exec: &mut sqlx::SqliteConnection,
    workspace_id: WorkspaceId,
    list_id: ListId,
    form_ids: &[String],
) -> sqlx::Result<()> {
    sqlx::query!(
        "DELETE FROM mailing_list_forms WHERE workspace_id = ? AND list_id = ?",
        workspace_id,
        list_id
    )
    .execute(&mut *exec)
    .await?;
    for form_id in form_ids {
        sqlx::query!(
            "INSERT OR IGNORE INTO mailing_list_forms (list_id, form_id, workspace_id)
             VALUES (?, ?, ?)",
            list_id,
            form_id,
            workspace_id,
        )
        .execute(&mut *exec)
        .await?;
    }
    Ok(())
}

pub(crate) async fn contact_counts(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    list_id: ListId,
) -> sqlx::Result<Counts> {
    let row = sqlx::query!(
        r#"SELECT COALESCE(SUM(status = 'pending'), 0) AS "pending!: i64",
                  COALESCE(SUM(status = 'subscribed'), 0) AS "subscribed!: i64",
                  COALESCE(SUM(status = 'unsubscribed'), 0) AS "unsubscribed!: i64"
           FROM mailing_contacts WHERE workspace_id = ? AND list_id = ?"#,
        workspace_id,
        list_id,
    )
    .fetch_one(exec)
    .await?;
    Ok(Counts { pending: row.pending, subscribed: row.subscribed, unsubscribed: row.unsubscribed })
}

// ---------------------------------------------------------------- contacts

pub(crate) async fn insert_contact(
    exec: impl SqliteExecutor<'_>,
    row: &ContactRow,
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO mailing_contacts (id, workspace_id, list_id, email, name, tags, attributes,
                                       status, source, confirm_token, confirm_sent_at,
                                       unsubscribe_token, subscribed_at, unsubscribed_at,
                                       created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        row.id,
        row.workspace_id,
        row.list_id,
        row.email,
        row.name,
        row.tags,
        row.attributes,
        row.status,
        row.source,
        row.confirm_token,
        row.confirm_sent_at,
        row.unsubscribe_token,
        row.subscribed_at,
        row.unsubscribed_at,
        row.created_at,
        row.updated_at,
    )
    .execute(exec)
    .await?;
    Ok(())
}

/// Writes every changeable column of `row`, matched by workspace and ID.
pub(crate) async fn update_contact(
    exec: impl SqliteExecutor<'_>,
    row: &ContactRow,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE mailing_contacts SET name = ?, tags = ?, attributes = ?, status = ?,
                                     confirm_token = ?, confirm_sent_at = ?, subscribed_at = ?,
                                     unsubscribed_at = ?, updated_at = ?
         WHERE workspace_id = ? AND id = ?",
        row.name,
        row.tags,
        row.attributes,
        row.status,
        row.confirm_token,
        row.confirm_sent_at,
        row.subscribed_at,
        row.unsubscribed_at,
        row.updated_at,
        row.workspace_id,
        row.id,
    )
    .execute(exec)
    .await?;
    Ok(())
}

pub(crate) async fn find_contact(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: ContactId,
) -> sqlx::Result<Option<ContactRow>> {
    sqlx::query_as!(
        ContactRow,
        r#"SELECT id AS "id: ContactId", workspace_id AS "workspace_id: WorkspaceId",
                  list_id AS "list_id: ListId", email, name, tags, attributes, status, source,
                  confirm_token,
                  confirm_sent_at AS "confirm_sent_at: UnixMillis", unsubscribe_token,
                  subscribed_at AS "subscribed_at: UnixMillis",
                  unsubscribed_at AS "unsubscribed_at: UnixMillis",
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM mailing_contacts WHERE workspace_id = ? AND id = ?"#,
        workspace_id,
        id,
    )
    .fetch_optional(exec)
    .await
}

/// The contact for a lower-case address on a list.
pub(crate) async fn find_contact_by_email(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    list_id: ListId,
    email: &str,
) -> sqlx::Result<Option<ContactRow>> {
    sqlx::query_as!(
        ContactRow,
        r#"SELECT id AS "id: ContactId", workspace_id AS "workspace_id: WorkspaceId",
                  list_id AS "list_id: ListId", email, name, tags, attributes, status, source,
                  confirm_token,
                  confirm_sent_at AS "confirm_sent_at: UnixMillis", unsubscribe_token,
                  subscribed_at AS "subscribed_at: UnixMillis",
                  unsubscribed_at AS "unsubscribed_at: UnixMillis",
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM mailing_contacts WHERE workspace_id = ? AND list_id = ? AND email = ?"#,
        workspace_id,
        list_id,
        email,
    )
    .fetch_optional(exec)
    .await
}

/// The contact a confirm link names, in any workspace.
pub(crate) async fn find_by_confirm_token(
    exec: impl SqliteExecutor<'_>,
    token: &str,
) -> sqlx::Result<Option<ContactRow>> {
    sqlx::query_as!(
        ContactRow,
        r#"SELECT id AS "id: ContactId", workspace_id AS "workspace_id: WorkspaceId",
                  list_id AS "list_id: ListId", email, name, tags, attributes, status, source,
                  confirm_token,
                  confirm_sent_at AS "confirm_sent_at: UnixMillis", unsubscribe_token,
                  subscribed_at AS "subscribed_at: UnixMillis",
                  unsubscribed_at AS "unsubscribed_at: UnixMillis",
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM mailing_contacts WHERE confirm_token = ?"#,
        token,
    )
    .fetch_optional(exec)
    .await
}

/// The contact an unsubscribe link names, in any workspace.
pub(crate) async fn find_by_unsubscribe_token(
    exec: impl SqliteExecutor<'_>,
    token: &str,
) -> sqlx::Result<Option<ContactRow>> {
    sqlx::query_as!(
        ContactRow,
        r#"SELECT id AS "id: ContactId", workspace_id AS "workspace_id: WorkspaceId",
                  list_id AS "list_id: ListId", email, name, tags, attributes, status, source,
                  confirm_token,
                  confirm_sent_at AS "confirm_sent_at: UnixMillis", unsubscribe_token,
                  subscribed_at AS "subscribed_at: UnixMillis",
                  unsubscribed_at AS "unsubscribed_at: UnixMillis",
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM mailing_contacts WHERE unsubscribe_token = ?"#,
        token,
    )
    .fetch_optional(exec)
    .await
}

/// Contacts of a list newest first, matching `filter`.
pub(crate) async fn list_contacts(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    list_id: ListId,
    filter: &ContactFilter<'_>,
    limit: i64,
) -> sqlx::Result<Vec<ContactRow>> {
    let q = filter.q.map(str::to_lowercase);
    sqlx::query_as!(
        ContactRow,
        r#"SELECT id AS "id: ContactId", workspace_id AS "workspace_id: WorkspaceId",
                  list_id AS "list_id: ListId", email, name, tags, attributes, status, source,
                  confirm_token,
                  confirm_sent_at AS "confirm_sent_at: UnixMillis", unsubscribe_token,
                  subscribed_at AS "subscribed_at: UnixMillis",
                  unsubscribed_at AS "unsubscribed_at: UnixMillis",
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM mailing_contacts c
           WHERE workspace_id = ?1 AND list_id = ?2
             AND (?3 IS NULL OR status = ?3)
             AND (?4 IS NULL OR EXISTS (SELECT 1 FROM json_each(c.tags) t WHERE t.value = ?4))
             AND (?5 IS NULL OR instr(email, ?5) > 0 OR instr(lower(COALESCE(name, '')), ?5) > 0)
             AND (?6 IS NULL OR id < ?6)
           ORDER BY id DESC LIMIT ?7"#,
        workspace_id,
        list_id,
        filter.status,
        filter.tag,
        q,
        filter.before,
        limit,
    )
    .fetch_all(exec)
    .await
}

pub(crate) async fn delete_contact(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: ContactId,
) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        "DELETE FROM mailing_contacts WHERE workspace_id = ? AND id = ?",
        workspace_id,
        id
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Up to `limit` of the broadcast's recipients after `after` in ID order:
/// its list's subscribed contacts that match its segment.
///
/// The segment arrives as one JSON parameter read through `json_each`, so
/// nothing in it reaches SQL text. Attribute conditions match on
/// `json_each`'s `key` column and a type class (numbers match numbers,
/// whether integer or real). [`count_audience`] uses the same filter.
pub(crate) async fn subscribed_after(
    exec: impl SqliteExecutor<'_>,
    broadcast: &BroadcastRow,
    after: Option<ContactId>,
    limit: i64,
) -> sqlx::Result<Vec<(ContactId, String)>> {
    let rows = sqlx::query!(
        r#"SELECT id AS "id: ContactId", email FROM mailing_contacts c
           WHERE workspace_id = ?1 AND list_id = ?2 AND status = 'subscribed'
             AND NOT EXISTS (
               SELECT 1 FROM json_each(?3, '$.tags') want
               WHERE NOT EXISTS (SELECT 1 FROM json_each(c.tags) t WHERE t.value = want.value))
             AND NOT EXISTS (
               SELECT 1 FROM json_each(?3, '$.attributes') cond
               WHERE NOT EXISTS (
                 SELECT 1 FROM json_each(c.attributes) a
                 WHERE a.key = json_extract(cond.value, '$.key')
                   AND a.value = json_extract(cond.value, '$.equals')
                   AND (CASE WHEN a.type IN ('integer', 'real') THEN 'number' ELSE a.type END)
                     = (CASE WHEN json_type(cond.value, '$.equals') IN ('integer', 'real')
                             THEN 'number' ELSE json_type(cond.value, '$.equals') END)))
             AND (json_extract(?3, '$.joined_after') IS NULL
                  OR subscribed_at >= json_extract(?3, '$.joined_after'))
             AND (json_extract(?3, '$.joined_before') IS NULL
                  OR subscribed_at < json_extract(?3, '$.joined_before'))
             AND (?4 IS NULL OR id > ?4)
           ORDER BY id LIMIT ?5"#,
        broadcast.workspace_id,
        broadcast.list_id,
        broadcast.segment,
        after,
        limit,
    )
    .fetch_all(exec)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.email)).collect())
}

/// How many subscribed contacts of the list match `segment` (JSON), with
/// the filter of [`subscribed_after`].
pub(crate) async fn count_audience(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    list_id: ListId,
    segment: &str,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!: i64" FROM mailing_contacts c
           WHERE workspace_id = ?1 AND list_id = ?2 AND status = 'subscribed'
             AND NOT EXISTS (
               SELECT 1 FROM json_each(?3, '$.tags') want
               WHERE NOT EXISTS (SELECT 1 FROM json_each(c.tags) t WHERE t.value = want.value))
             AND NOT EXISTS (
               SELECT 1 FROM json_each(?3, '$.attributes') cond
               WHERE NOT EXISTS (
                 SELECT 1 FROM json_each(c.attributes) a
                 WHERE a.key = json_extract(cond.value, '$.key')
                   AND a.value = json_extract(cond.value, '$.equals')
                   AND (CASE WHEN a.type IN ('integer', 'real') THEN 'number' ELSE a.type END)
                     = (CASE WHEN json_type(cond.value, '$.equals') IN ('integer', 'real')
                             THEN 'number' ELSE json_type(cond.value, '$.equals') END)))
             AND (json_extract(?3, '$.joined_after') IS NULL
                  OR subscribed_at >= json_extract(?3, '$.joined_after'))
             AND (json_extract(?3, '$.joined_before') IS NULL
                  OR subscribed_at < json_extract(?3, '$.joined_before'))"#,
        workspace_id,
        list_id,
        segment,
    )
    .fetch_one(exec)
    .await
}

// ---------------------------------------------------------------- broadcasts

pub(crate) async fn insert_broadcast(
    exec: impl SqliteExecutor<'_>,
    row: &BroadcastRow,
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO mailing_broadcasts (id, workspace_id, list_id, subject, body_md, segment, status,
                                         recipients, sent_at, created_at, updated_at, send_at,
                                         paused_at, pause_reason, failures_in_row, archived)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        row.id,
        row.workspace_id,
        row.list_id,
        row.subject,
        row.body_md,
        row.segment,
        row.status,
        row.recipients,
        row.sent_at,
        row.created_at,
        row.updated_at,
        row.send_at,
        row.paused_at,
        row.pause_reason,
        row.failures_in_row,
        row.archived,
    )
    .execute(exec)
    .await?;
    Ok(())
}

/// Writes every changeable column of `row` but `archived`, matched by
/// workspace and ID. `archived` changes only through
/// [`set_broadcast_archived`], so the fan-out, which holds a row across
/// batches, never undoes a toggle made while it runs. It can still write
/// back an older `updated_at`.
pub(crate) async fn update_broadcast(
    exec: impl SqliteExecutor<'_>,
    row: &BroadcastRow,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE mailing_broadcasts SET list_id = ?, subject = ?, body_md = ?, segment = ?, status = ?,
                                       recipients = ?, sent_at = ?, updated_at = ?, send_at = ?,
                                       paused_at = ?, pause_reason = ?, failures_in_row = ?
         WHERE workspace_id = ? AND id = ?",
        row.list_id,
        row.subject,
        row.body_md,
        row.segment,
        row.status,
        row.recipients,
        row.sent_at,
        row.updated_at,
        row.send_at,
        row.paused_at,
        row.pause_reason,
        row.failures_in_row,
        row.workspace_id,
        row.id,
    )
    .execute(exec)
    .await?;
    Ok(())
}

pub(crate) async fn find_broadcast(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: BroadcastId,
) -> sqlx::Result<Option<BroadcastRow>> {
    sqlx::query_as!(
        BroadcastRow,
        r#"SELECT id AS "id: BroadcastId", workspace_id AS "workspace_id: WorkspaceId",
                  list_id AS "list_id: ListId", subject, body_md, segment, status, recipients,
                  sent_at AS "sent_at: UnixMillis", created_at AS "created_at: UnixMillis",
                  updated_at AS "updated_at: UnixMillis", send_at AS "send_at: UnixMillis",
                  paused_at AS "paused_at: UnixMillis", pause_reason, failures_in_row,
                  archived AS "archived: bool"
           FROM mailing_broadcasts WHERE workspace_id = ? AND id = ?"#,
        workspace_id,
        id,
    )
    .fetch_optional(exec)
    .await
}

pub(crate) async fn set_broadcast_archived(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: BroadcastId,
    archived: bool,
    now: UnixMillis,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE mailing_broadcasts SET archived = ?, updated_at = ? WHERE workspace_id = ? AND id = ?",
        archived,
        now,
        workspace_id,
        id,
    )
    .execute(exec)
    .await?;
    Ok(())
}

/// The list whose archive URL names `key`, if its archive is on. The key
/// is unguessable and arrives before the workspace is known, so the
/// workspace comes from the row.
pub(crate) async fn find_archive_list(
    exec: impl SqliteExecutor<'_>,
    key: &str,
) -> sqlx::Result<Option<ListRow>> {
    sqlx::query_as!(
        ListRow,
        r#"SELECT id AS "id: ListId", workspace_id AS "workspace_id: WorkspaceId",
                  project_id AS "project_id: ProjectId", name, description,
                  double_opt_in AS "double_opt_in: bool", footer,
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis",
                  archive AS "archive: bool", archive_key
           FROM mailing_lists WHERE archive_key = ? AND archive = 1"#,
        key,
    )
    .fetch_optional(exec)
    .await
}

/// A broadcast as the public archive shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ArchiveIssue {
    pub(crate) id: BroadcastId,
    pub(crate) subject: String,
    pub(crate) body_md: String,
    pub(crate) sent_at: UnixMillis,
}

/// The list's archived broadcasts that finished sending, newest first; only
/// `only` when given. A paused broadcast stays out until it resumes.
pub(crate) async fn archive_issues(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    list_id: ListId,
    only: Option<BroadcastId>,
    limit: i64,
) -> sqlx::Result<Vec<ArchiveIssue>> {
    sqlx::query_as!(
        ArchiveIssue,
        r#"SELECT id AS "id!: BroadcastId", subject, body_md, sent_at AS "sent_at!: UnixMillis"
           FROM mailing_broadcasts
           WHERE workspace_id = ?1 AND list_id = ?2 AND archived = 1 AND status = 'sent'
             AND paused_at IS NULL AND sent_at IS NOT NULL
             AND (?3 IS NULL OR id = ?3)
           ORDER BY sent_at DESC, id DESC
           LIMIT ?4"#,
        workspace_id,
        list_id,
        only,
        limit,
    )
    .fetch_all(exec)
    .await
}

/// Broadcasts newest first, only those of `project_id`'s lists or of
/// `list_id` when given.
pub(crate) async fn list_broadcasts(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    project_id: Option<ProjectId>,
    list_id: Option<ListId>,
) -> sqlx::Result<Vec<BroadcastRow>> {
    sqlx::query_as!(
        BroadcastRow,
        r#"SELECT b.id AS "id: BroadcastId", b.workspace_id AS "workspace_id: WorkspaceId",
                  b.list_id AS "list_id: ListId", b.subject, b.body_md, b.segment, b.status,
                  b.recipients, b.sent_at AS "sent_at: UnixMillis",
                  b.created_at AS "created_at: UnixMillis", b.updated_at AS "updated_at: UnixMillis",
                  b.send_at AS "send_at: UnixMillis", b.paused_at AS "paused_at: UnixMillis",
                  b.pause_reason, b.failures_in_row, b.archived AS "archived: bool"
           FROM mailing_broadcasts b
           JOIN mailing_lists l ON l.id = b.list_id AND l.workspace_id = b.workspace_id
           WHERE b.workspace_id = ?1 AND (?2 IS NULL OR l.project_id = ?2)
             AND (?3 IS NULL OR b.list_id = ?3)
           ORDER BY b.id DESC"#,
        workspace_id,
        project_id,
        list_id,
    )
    .fetch_all(exec)
    .await
}

pub(crate) async fn delete_broadcast(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: BroadcastId,
) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        "DELETE FROM mailing_broadcasts WHERE workspace_id = ? AND id = ?",
        workspace_id,
        id
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Clears the breaker's count after a broadcast delivery went out.
pub(crate) async fn broadcast_send_ok(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: BroadcastId,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE mailing_broadcasts SET failures_in_row = 0
         WHERE workspace_id = ? AND id = ? AND failures_in_row != 0",
        workspace_id,
        id,
    )
    .execute(exec)
    .await?;
    Ok(())
}

/// When the breaker pauses a broadcast, and what it records.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pause<'a> {
    pub(crate) limit: i64,
    pub(crate) reason: &'a str,
    pub(crate) now: UnixMillis,
}

/// Counts a delivery's first failed attempt toward the breaker and pauses
/// the broadcast when the count reaches `pause.limit`. True when this call
/// paused it.
pub(crate) async fn broadcast_send_failed(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: BroadcastId,
    pause: Pause<'_>,
) -> sqlx::Result<bool> {
    // The right-hand sides see the row as it was before the update.
    let paused = sqlx::query_scalar!(
        r#"UPDATE mailing_broadcasts
           SET failures_in_row = failures_in_row + 1,
               paused_at = CASE WHEN paused_at IS NULL AND failures_in_row + 1 >= ?3
                                THEN ?5 ELSE paused_at END,
               pause_reason = CASE WHEN paused_at IS NULL AND failures_in_row + 1 >= ?3
                                   THEN ?4 ELSE pause_reason END
           WHERE workspace_id = ?1 AND id = ?2
           RETURNING failures_in_row = ?3 AS "paused!: bool""#,
        workspace_id,
        id,
        pause.limit,
        pause.reason,
        pause.now,
    )
    .fetch_optional(exec)
    .await?;
    Ok(paused.unwrap_or(false))
}

// ---------------------------------------------------------------- deliveries

/// Inserts `row` unless the broadcast or the step already has a delivery for
/// the contact or enrollment. True when it was inserted.
pub(crate) async fn insert_delivery(
    exec: impl SqliteExecutor<'_>,
    row: &DeliveryRow,
) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        "INSERT OR IGNORE INTO mailing_deliveries
           (id, workspace_id, list_id, contact_id, kind, broadcast_id, enrollment_id, step_id,
            to_email, subject, status, error, attempts, created_at, sent_at, provider_id, event,
            event_at, track_token, track_links, opened_at, clicked_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        row.id,
        row.workspace_id,
        row.list_id,
        row.contact_id,
        row.kind,
        row.broadcast_id,
        row.enrollment_id,
        row.step_id,
        row.to_email,
        row.subject,
        row.status,
        row.error,
        row.attempts,
        row.created_at,
        row.sent_at,
        row.provider_id,
        row.event,
        row.event_at,
        row.track_token,
        row.track_links,
        row.opened_at,
        row.clicked_at,
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub(crate) async fn find_delivery(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: DeliveryId,
) -> sqlx::Result<Option<DeliveryRow>> {
    sqlx::query_as!(
        DeliveryRow,
        r#"SELECT id AS "id: DeliveryId", workspace_id AS "workspace_id: WorkspaceId",
                  list_id AS "list_id: ListId", contact_id AS "contact_id: ContactId", kind,
                  broadcast_id AS "broadcast_id: BroadcastId",
                  enrollment_id AS "enrollment_id: EnrollmentId", step_id AS "step_id: StepId",
                  to_email, subject, status, error, attempts, resends,
                  created_at AS "created_at: UnixMillis", sent_at AS "sent_at: UnixMillis",
                  provider_id, event, event_at AS "event_at: UnixMillis",
                  track_token, track_links, opened_at AS "opened_at: UnixMillis",
                  clicked_at AS "clicked_at: UnixMillis"
           FROM mailing_deliveries WHERE workspace_id = ? AND id = ?"#,
        workspace_id,
        id,
    )
    .fetch_optional(exec)
    .await
}

/// Saves a delivery's tracking token and links before its send.
pub(crate) async fn set_tracking(
    exec: impl SqliteExecutor<'_>,
    row: &DeliveryRow,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE mailing_deliveries SET track_token = ?, track_links = ?
         WHERE workspace_id = ? AND id = ?",
        row.track_token,
        row.track_links,
        row.workspace_id,
        row.id,
    )
    .execute(exec)
    .await?;
    Ok(())
}

/// Records the outcome of a send attempt.
pub(crate) async fn mark_delivery(
    exec: impl SqliteExecutor<'_>,
    row: &DeliveryRow,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE mailing_deliveries SET status = ?, error = ?, attempts = ?, sent_at = ?,
           provider_id = ?
         WHERE workspace_id = ? AND id = ?",
        row.status,
        row.error,
        row.attempts,
        row.sent_at,
        row.provider_id,
        row.workspace_id,
        row.id,
    )
    .execute(exec)
    .await?;
    Ok(())
}

/// Deliveries newest first, matching `filter`.
pub(crate) async fn list_deliveries(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    filter: &DeliveryFilter<'_>,
    limit: i64,
) -> sqlx::Result<Vec<DeliveryRow>> {
    sqlx::query_as!(
        DeliveryRow,
        r#"SELECT id AS "id: DeliveryId", workspace_id AS "workspace_id: WorkspaceId",
                  list_id AS "list_id: ListId", contact_id AS "contact_id: ContactId", kind,
                  broadcast_id AS "broadcast_id: BroadcastId",
                  enrollment_id AS "enrollment_id: EnrollmentId", step_id AS "step_id: StepId",
                  to_email, subject, status, error, attempts, resends,
                  created_at AS "created_at: UnixMillis", sent_at AS "sent_at: UnixMillis",
                  provider_id, event, event_at AS "event_at: UnixMillis",
                  track_token, track_links, opened_at AS "opened_at: UnixMillis",
                  clicked_at AS "clicked_at: UnixMillis"
           FROM mailing_deliveries
           WHERE workspace_id = ?1 AND kind != 'test'
             AND (?2 IS NULL OR broadcast_id = ?2)
             AND (?3 IS NULL OR contact_id = ?3)
             AND (?4 IS NULL OR status = ?4)
             AND (?5 IS NULL OR id < ?5)
             AND (?6 IS NULL OR enrollment_id IN
                   (SELECT id FROM mailing_enrollments WHERE workspace_id = ?1 AND sequence_id = ?6))
           ORDER BY id DESC LIMIT ?7"#,
        workspace_id,
        filter.broadcast_id,
        filter.contact_id,
        filter.status,
        filter.before,
        filter.sequence_id,
        limit,
    )
    .fetch_all(exec)
    .await
}

/// Confirm mails queued for a list since `since`.
pub(crate) async fn confirms_since(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    list_id: ListId,
    since: UnixMillis,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!: i64" FROM mailing_deliveries
           WHERE workspace_id = ? AND list_id = ? AND kind = 'confirm' AND created_at >= ?"#,
        workspace_id,
        list_id,
        since,
    )
    .fetch_one(exec)
    .await
}

/// Test sends queued in the workspace since `since`.
pub(crate) async fn tests_since(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    since: UnixMillis,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!: i64" FROM mailing_deliveries
           WHERE workspace_id = ? AND kind = 'test' AND created_at >= ?"#,
        workspace_id,
        since,
    )
    .fetch_one(exec)
    .await
}

/// The broadcast's highest contact ID with a delivery, where fan-out resumes.
pub(crate) async fn last_broadcast_contact(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    broadcast_id: BroadcastId,
) -> sqlx::Result<Option<ContactId>> {
    sqlx::query_scalar!(
        r#"SELECT MAX(contact_id) AS "contact_id: ContactId" FROM mailing_deliveries
           WHERE workspace_id = ? AND broadcast_id = ? AND kind = 'broadcast'"#,
        workspace_id,
        broadcast_id,
    )
    .fetch_one(exec)
    .await
}

/// Broadcast deliveries of the broadcast.
pub(crate) async fn broadcast_recipients(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    broadcast_id: BroadcastId,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!: i64" FROM mailing_deliveries
           WHERE workspace_id = ? AND broadcast_id = ? AND kind = 'broadcast'"#,
        workspace_id,
        broadcast_id,
    )
    .fetch_one(exec)
    .await
}

/// A broadcast's deliveries by status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DeliveryCounts {
    pub(crate) queued: i64,
    pub(crate) sent: i64,
    pub(crate) failed: i64,
    pub(crate) skipped: i64,
    pub(crate) bounced: i64,
    pub(crate) complained: i64,
}

pub(crate) async fn broadcast_delivery_counts(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    broadcast_id: BroadcastId,
) -> sqlx::Result<DeliveryCounts> {
    sqlx::query_as!(
        DeliveryCounts,
        r#"SELECT COALESCE(SUM(status = 'queued'), 0) AS "queued!: i64",
                  COALESCE(SUM(status = 'sent'), 0) AS "sent!: i64",
                  COALESCE(SUM(status = 'failed'), 0) AS "failed!: i64",
                  COALESCE(SUM(status = 'skipped'), 0) AS "skipped!: i64",
                  COALESCE(SUM(event = 'bounced'), 0) AS "bounced!: i64",
                  COALESCE(SUM(event = 'complained'), 0) AS "complained!: i64"
           FROM mailing_deliveries
           WHERE workspace_id = ? AND broadcast_id = ? AND kind = 'broadcast'"#,
        workspace_id,
        broadcast_id,
    )
    .fetch_one(exec)
    .await
}

/// Puts a broadcast's failed deliveries back in the queue and returns their
/// IDs. Rows in any other status stay as they are, so a second call finds
/// nothing to do until a resent mail fails again.
pub(crate) async fn requeue_failed(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    broadcast_id: BroadcastId,
) -> sqlx::Result<Vec<DeliveryId>> {
    sqlx::query_scalar!(
        r#"UPDATE mailing_deliveries SET status = 'queued', resends = resends + 1
           WHERE workspace_id = ? AND broadcast_id = ? AND kind = 'broadcast'
             AND status = 'failed'
           RETURNING id AS "id: DeliveryId""#,
        workspace_id,
        broadcast_id,
    )
    .fetch_all(exec)
    .await
}

/// Parks a broadcast delivery while its broadcast is paused: its job ends,
/// and only Resume queues it again. The pause is checked in the same
/// statement, so a Resume that just ran can't leave the row parked with no
/// job. False when the broadcast is no longer paused.
pub(crate) async fn park_if_paused(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: DeliveryId,
    now: UnixMillis,
) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        "UPDATE mailing_deliveries SET parked_at = ?1
         WHERE workspace_id = ?2 AND id = ?3
           AND EXISTS (SELECT 1 FROM mailing_broadcasts b
                       WHERE b.workspace_id = ?2 AND b.id = mailing_deliveries.broadcast_id
                         AND b.paused_at IS NOT NULL)",
        now,
        workspace_id,
        id,
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Unparks a broadcast's parked deliveries and returns their IDs, so each
/// gets one new job.
pub(crate) async fn unpark_deliveries(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    broadcast_id: BroadcastId,
) -> sqlx::Result<Vec<DeliveryId>> {
    sqlx::query_scalar!(
        r#"UPDATE mailing_deliveries SET parked_at = NULL
           WHERE workspace_id = ? AND broadcast_id = ? AND parked_at IS NOT NULL
           RETURNING id AS "id: DeliveryId""#,
        workspace_id,
        broadcast_id,
    )
    .fetch_all(exec)
    .await
}

/// The delivery with this ID in any workspace, for provider events: the
/// event carries only the ID bizkit gave the provider.
pub(crate) async fn find_delivery_for_event(
    exec: impl SqliteExecutor<'_>,
    id: DeliveryId,
) -> sqlx::Result<Option<(WorkspaceId, DeliveryId, String)>> {
    let row = sqlx::query!(
        r#"SELECT workspace_id AS "workspace_id: WorkspaceId", id AS "id: DeliveryId", to_email
           FROM mailing_deliveries WHERE id = ?"#,
        id,
    )
    .fetch_optional(exec)
    .await?;
    Ok(row.map(|r| (r.workspace_id, r.id, r.to_email)))
}

/// The delivery whose provider message ID is `provider_id`, in any
/// workspace.
pub(crate) async fn find_delivery_by_provider_id(
    exec: impl SqliteExecutor<'_>,
    provider_id: &str,
) -> sqlx::Result<Option<(WorkspaceId, DeliveryId, String)>> {
    let row = sqlx::query!(
        r#"SELECT workspace_id AS "workspace_id: WorkspaceId", id AS "id: DeliveryId", to_email
           FROM mailing_deliveries WHERE provider_id = ? ORDER BY id DESC LIMIT 1"#,
        provider_id,
    )
    .fetch_optional(exec)
    .await?;
    Ok(row.map(|r| (r.workspace_id, r.id, r.to_email)))
}

/// Records a provider event on a delivery. A complaint wins over a bounce;
/// the first time of each kind stays.
pub(crate) async fn mark_delivery_event(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: DeliveryId,
    event: &str,
    at: UnixMillis,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE mailing_deliveries SET event = ?3, event_at = ?4
         WHERE workspace_id = ?1 AND id = ?2
           AND (event IS NULL OR (event = 'bounced' AND ?3 = 'complained'))",
        workspace_id,
        id,
        event,
        at,
    )
    .execute(exec)
    .await?;
    Ok(())
}

// ---------------------------------------------------------------- suppressions

/// A `mailing_suppressions` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SuppressionRow {
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) email: String,
    pub(crate) reason: String,
    pub(crate) delivery_id: Option<DeliveryId>,
    pub(crate) note: Option<String>,
    pub(crate) created_at: UnixMillis,
}

/// Inserts `row` unless the address is already suppressed. A complaint
/// replaces a bounce or manual entry, since it is the stronger reason and
/// the one that can't be removed. True when the row was written.
pub(crate) async fn upsert_suppression(
    exec: impl SqliteExecutor<'_>,
    row: &SuppressionRow,
) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        "INSERT INTO mailing_suppressions
           (workspace_id, email, reason, delivery_id, note, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (workspace_id, email) DO UPDATE
           SET reason = excluded.reason, delivery_id = excluded.delivery_id,
               created_at = excluded.created_at
           WHERE excluded.reason = 'complaint' AND mailing_suppressions.reason != 'complaint'",
        row.workspace_id,
        row.email,
        row.reason,
        row.delivery_id,
        row.note,
        row.created_at,
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub(crate) async fn find_suppression(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email: &str,
) -> sqlx::Result<Option<SuppressionRow>> {
    sqlx::query_as!(
        SuppressionRow,
        r#"SELECT workspace_id AS "workspace_id: WorkspaceId", email, reason,
                  delivery_id AS "delivery_id: DeliveryId", note,
                  created_at AS "created_at: UnixMillis"
           FROM mailing_suppressions WHERE workspace_id = ? AND email = ?"#,
        workspace_id,
        email,
    )
    .fetch_optional(exec)
    .await
}

/// The filters of the suppression list.
#[derive(Debug, Clone, Default)]
pub(crate) struct SuppressionFilter<'a> {
    /// A substring of the address.
    pub(crate) q: Option<&'a str>,
    pub(crate) reason: Option<&'a str>,
    /// Addresses after this one, for the next page.
    pub(crate) after: Option<&'a str>,
}

/// Suppressions by address, matching `filter`.
pub(crate) async fn list_suppressions(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    filter: &SuppressionFilter<'_>,
    limit: i64,
) -> sqlx::Result<Vec<SuppressionRow>> {
    sqlx::query_as!(
        SuppressionRow,
        r#"SELECT workspace_id AS "workspace_id: WorkspaceId", email, reason,
                  delivery_id AS "delivery_id: DeliveryId", note,
                  created_at AS "created_at: UnixMillis"
           FROM mailing_suppressions
           WHERE workspace_id = ?1
             AND (?2 IS NULL OR instr(email, ?2) > 0)
             AND (?3 IS NULL OR reason = ?3)
             AND (?4 IS NULL OR email > ?4)
           ORDER BY email LIMIT ?5"#,
        workspace_id,
        filter.q,
        filter.reason,
        filter.after,
        limit,
    )
    .fetch_all(exec)
    .await
}

pub(crate) async fn delete_suppression(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email: &str,
) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        "DELETE FROM mailing_suppressions WHERE workspace_id = ? AND email = ?",
        workspace_id,
        email,
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Every contact row with `email` in the workspace, on any list.
pub(crate) async fn contacts_by_email(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email: &str,
) -> sqlx::Result<Vec<ContactId>> {
    sqlx::query_scalar!(
        r#"SELECT id AS "id: ContactId" FROM mailing_contacts
           WHERE workspace_id = ? AND email = ? ORDER BY id"#,
        workspace_id,
        email,
    )
    .fetch_all(exec)
    .await
}

// ---------------------------------------------------------------- erasures

/// Records an erased address by hash. False when it was recorded before.
pub(crate) async fn insert_erasure(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email_hash: &str,
    now: UnixMillis,
) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        "INSERT OR IGNORE INTO mailing_erasures (workspace_id, email_hash, created_at)
         VALUES (?, ?, ?)",
        workspace_id,
        email_hash,
        now,
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Whether the address with `email_hash` was erased from the workspace.
pub(crate) async fn is_erased(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email_hash: &str,
) -> sqlx::Result<bool> {
    let found = sqlx::query_scalar!(
        "SELECT 1 FROM mailing_erasures WHERE workspace_id = ? AND email_hash = ?",
        workspace_id,
        email_hash,
    )
    .fetch_optional(exec)
    .await?;
    Ok(found.is_some())
}

// ---------------------------------------------------------------- privacy

/// A contact row of an address with its list, for an export.
#[derive(Debug, Clone)]
pub(crate) struct AddressContactRow {
    pub(crate) contact: ContactRow,
    pub(crate) list_name: String,
    pub(crate) project_id: ProjectId,
}

/// Every contact row with `email` in the workspace, with its list, by list
/// name. With `project_id`, only rows on that project's lists.
pub(crate) async fn address_contacts(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email: &str,
    project_id: Option<ProjectId>,
) -> sqlx::Result<Vec<AddressContactRow>> {
    let rows = sqlx::query!(
        r#"SELECT c.id AS "id: ContactId", c.workspace_id AS "workspace_id: WorkspaceId",
                  c.list_id AS "list_id: ListId", c.email, c.name, c.tags, c.attributes, c.status,
                  c.source,
                  c.confirm_token, c.confirm_sent_at AS "confirm_sent_at: UnixMillis",
                  c.unsubscribe_token, c.subscribed_at AS "subscribed_at: UnixMillis",
                  c.unsubscribed_at AS "unsubscribed_at: UnixMillis",
                  c.created_at AS "created_at: UnixMillis", c.updated_at AS "updated_at: UnixMillis",
                  l.name AS list_name, l.project_id AS "project_id: ProjectId"
           FROM mailing_contacts c
           JOIN mailing_lists l ON l.id = c.list_id AND l.workspace_id = c.workspace_id
           WHERE c.workspace_id = ?1 AND c.email = ?2 AND (?3 IS NULL OR l.project_id = ?3)
           ORDER BY l.name, l.id"#,
        workspace_id,
        email,
        project_id,
    )
    .fetch_all(exec)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| AddressContactRow {
            contact: ContactRow {
                id: r.id,
                workspace_id: r.workspace_id,
                list_id: r.list_id,
                email: r.email,
                name: r.name,
                tags: r.tags,
                attributes: r.attributes,
                status: r.status,
                source: r.source,
                confirm_token: r.confirm_token,
                confirm_sent_at: r.confirm_sent_at,
                unsubscribe_token: r.unsubscribe_token,
                subscribed_at: r.subscribed_at,
                unsubscribed_at: r.unsubscribed_at,
                created_at: r.created_at,
                updated_at: r.updated_at,
            },
            list_name: r.list_name,
            project_id: r.project_id,
        })
        .collect())
}

/// The sequence runs of every contact row with `email` in the workspace.
pub(crate) async fn address_enrollments(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email: &str,
) -> sqlx::Result<Vec<EnrollmentView>> {
    sqlx::query_as!(
        EnrollmentView,
        r#"SELECT e.id AS "id: EnrollmentId", e.sequence_id AS "sequence_id: SequenceId",
                  e.contact_id AS "contact_id: ContactId", c.email, e.status,
                  (SELECT COUNT(*) FROM mailing_deliveries d
                   JOIN mailing_steps s ON s.id = d.step_id AND s.sequence_id = e.sequence_id
                   WHERE d.workspace_id = e.workspace_id AND d.enrollment_id = e.id) AS "steps_done!: i64",
                  e.next_run_at AS "next_run_at: UnixMillis",
                  (SELECT v.converted_at FROM mailing_conversions v
                   JOIN mailing_sequences q ON q.id = e.sequence_id AND v.goal_id = q.goal_id
                   WHERE v.enrollment_id = e.id) AS "converted_at: UnixMillis",
                  e.created_at AS "created_at: UnixMillis", e.updated_at AS "updated_at: UnixMillis"
           FROM mailing_enrollments e
           JOIN mailing_contacts c ON c.id = e.contact_id AND c.workspace_id = e.workspace_id
           WHERE e.workspace_id = ? AND c.email = ?
           ORDER BY e.id"#,
        workspace_id,
        email,
    )
    .fetch_all(exec)
    .await
}

/// Deliveries to the lower-case `email` in the workspace, test sends
/// included, newest first.
pub(crate) async fn address_deliveries(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email: &str,
) -> sqlx::Result<Vec<DeliveryRow>> {
    sqlx::query_as!(
        DeliveryRow,
        r#"SELECT id AS "id: DeliveryId", workspace_id AS "workspace_id: WorkspaceId",
                  list_id AS "list_id: ListId", contact_id AS "contact_id: ContactId", kind,
                  broadcast_id AS "broadcast_id: BroadcastId",
                  enrollment_id AS "enrollment_id: EnrollmentId", step_id AS "step_id: StepId",
                  to_email, subject, status, error, attempts, resends,
                  created_at AS "created_at: UnixMillis", sent_at AS "sent_at: UnixMillis",
                  provider_id, event, event_at AS "event_at: UnixMillis",
                  track_token, track_links, opened_at AS "opened_at: UnixMillis",
                  clicked_at AS "clicked_at: UnixMillis"
           FROM mailing_deliveries
           WHERE workspace_id = ? AND to_email = ?
           ORDER BY id DESC"#,
        workspace_id,
        email,
    )
    .fetch_all(exec)
    .await
}

/// Deletes every delivery to `email` in the workspace. Returns how many.
pub(crate) async fn delete_address_deliveries(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email: &str,
) -> sqlx::Result<u64> {
    let result = sqlx::query!(
        "DELETE FROM mailing_deliveries WHERE workspace_id = ? AND to_email = ?",
        workspace_id,
        email,
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected())
}

/// Deletes every contact row with `email` in the workspace; their sequence
/// runs go with them. Returns how many.
pub(crate) async fn delete_address_contacts(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email: &str,
) -> sqlx::Result<u64> {
    let result = sqlx::query!(
        "DELETE FROM mailing_contacts WHERE workspace_id = ? AND email = ?",
        workspace_id,
        email,
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected())
}

/// Replaces every broadcast pause reason that quotes `email`. The breaker
/// copies the last provider error there, and SMTP replies can name the
/// recipient. Returns how many changed.
pub(crate) async fn redact_pause_reasons(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email: &str,
    replacement: &str,
) -> sqlx::Result<u64> {
    let result = sqlx::query!(
        "UPDATE mailing_broadcasts SET pause_reason = ?3
         WHERE workspace_id = ?1 AND instr(lower(pause_reason), ?2) > 0",
        workspace_id,
        email,
        replacement,
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected())
}

/// The contact a manage link names, in any workspace. The link's signature
/// is the secret; the ID alone grants nothing.
pub(crate) async fn find_contact_any(
    exec: impl SqliteExecutor<'_>,
    id: ContactId,
) -> sqlx::Result<Option<ContactRow>> {
    sqlx::query_as!(
        ContactRow,
        r#"SELECT id AS "id: ContactId", workspace_id AS "workspace_id: WorkspaceId",
                  list_id AS "list_id: ListId", email, name, tags, attributes, status, source,
                  confirm_token,
                  confirm_sent_at AS "confirm_sent_at: UnixMillis", unsubscribe_token,
                  subscribed_at AS "subscribed_at: UnixMillis",
                  unsubscribed_at AS "unsubscribed_at: UnixMillis",
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM mailing_contacts WHERE id = ?"#,
        id,
    )
    .fetch_optional(exec)
    .await
}

/// The workspace's manage-link key.
pub(crate) async fn find_link_key(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar!("SELECT key FROM mailing_link_keys WHERE workspace_id = ?", workspace_id)
        .fetch_optional(exec)
        .await
}

/// Stores `key` unless the workspace has one.
pub(crate) async fn insert_link_key(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    key: &str,
    now: UnixMillis,
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT OR IGNORE INTO mailing_link_keys (workspace_id, key, created_at) VALUES (?, ?, ?)",
        workspace_id,
        key,
        now,
    )
    .execute(exec)
    .await?;
    Ok(())
}

// ---------------------------------------------------------------- webhook tokens

/// Records a webhook token and drops tokens older than `cutoff`. False when
/// the token was already seen: a replay.
pub(crate) async fn claim_webhook_token(
    exec: &mut sqlx::SqliteConnection,
    token: &str,
    now: UnixMillis,
    cutoff: UnixMillis,
) -> sqlx::Result<bool> {
    sqlx::query!("DELETE FROM mailing_webhook_tokens WHERE seen_at < ?", cutoff)
        .execute(&mut *exec)
        .await?;
    let result = sqlx::query!(
        "INSERT OR IGNORE INTO mailing_webhook_tokens (token, seen_at) VALUES (?, ?)",
        token,
        now,
    )
    .execute(&mut *exec)
    .await?;
    Ok(result.rows_affected() == 1)
}

// ---------------------------------------------------------------- sequences

pub(crate) async fn insert_sequence(
    exec: impl SqliteExecutor<'_>,
    row: &SequenceRow,
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO mailing_sequences (id, workspace_id, list_id, name, trigger, enabled,
                                        tracking, goal_id, goal_window_days, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        row.id,
        row.workspace_id,
        row.list_id,
        row.name,
        row.trigger,
        row.enabled,
        row.tracking,
        row.goal_id,
        row.goal_window_days,
        row.created_at,
        row.updated_at,
    )
    .execute(exec)
    .await?;
    Ok(())
}

/// Writes every changeable column of `row`, matched by workspace and ID.
pub(crate) async fn update_sequence(
    exec: impl SqliteExecutor<'_>,
    row: &SequenceRow,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE mailing_sequences SET name = ?, trigger = ?, enabled = ?, tracking = ?,
           goal_id = ?, goal_window_days = ?, updated_at = ?
         WHERE workspace_id = ? AND id = ?",
        row.name,
        row.trigger,
        row.enabled,
        row.tracking,
        row.goal_id,
        row.goal_window_days,
        row.updated_at,
        row.workspace_id,
        row.id,
    )
    .execute(exec)
    .await?;
    Ok(())
}

pub(crate) async fn find_sequence(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: SequenceId,
) -> sqlx::Result<Option<SequenceRow>> {
    sqlx::query_as!(
        SequenceRow,
        r#"SELECT id AS "id: SequenceId", workspace_id AS "workspace_id: WorkspaceId",
                  list_id AS "list_id: ListId", name, trigger, enabled AS "enabled: bool", tracking AS "tracking: bool", goal_id, goal_window_days,
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM mailing_sequences WHERE workspace_id = ? AND id = ?"#,
        workspace_id,
        id,
    )
    .fetch_optional(exec)
    .await
}

/// The workspace's sequences among `ids`.
pub(crate) async fn find_sequences(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    ids: &[SequenceId],
) -> sqlx::Result<Vec<(SequenceRow, ProjectId)>> {
    let ids = json_text(&ids)?;
    let rows = sqlx::query!(
        r#"SELECT s.id AS "id: SequenceId", s.workspace_id AS "workspace_id: WorkspaceId",
                  s.list_id AS "list_id: ListId", s.name, s.trigger, s.enabled AS "enabled: bool", s.tracking AS "tracking: bool", s.goal_id, s.goal_window_days,
                  s.created_at AS "created_at: UnixMillis", s.updated_at AS "updated_at: UnixMillis",
                  l.project_id AS "project_id: ProjectId"
           FROM mailing_sequences s
           JOIN mailing_lists l ON l.id = s.list_id AND l.workspace_id = s.workspace_id
           WHERE s.workspace_id = ? AND s.id IN (SELECT value FROM json_each(?))
           ORDER BY s.name, s.id"#,
        workspace_id,
        ids,
    )
    .fetch_all(exec)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let row = SequenceRow {
                id: r.id,
                workspace_id: r.workspace_id,
                list_id: r.list_id,
                name: r.name,
                trigger: r.trigger,
                enabled: r.enabled,
                tracking: r.tracking,
                goal_id: r.goal_id,
                goal_window_days: r.goal_window_days,
                created_at: r.created_at,
                updated_at: r.updated_at,
            };
            (row, r.project_id)
        })
        .collect())
}

/// Sequences by name, only those of `project_id`'s lists or of `list_id`
/// when given.
pub(crate) async fn list_sequences(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    project_id: Option<ProjectId>,
    list_id: Option<ListId>,
) -> sqlx::Result<Vec<SequenceRow>> {
    sqlx::query_as!(
        SequenceRow,
        r#"SELECT s.id AS "id: SequenceId", s.workspace_id AS "workspace_id: WorkspaceId",
                  s.list_id AS "list_id: ListId", s.name, s.trigger, s.enabled AS "enabled: bool", s.tracking AS "tracking: bool", s.goal_id, s.goal_window_days,
                  s.created_at AS "created_at: UnixMillis", s.updated_at AS "updated_at: UnixMillis"
           FROM mailing_sequences s
           JOIN mailing_lists l ON l.id = s.list_id AND l.workspace_id = s.workspace_id
           WHERE s.workspace_id = ?1 AND (?2 IS NULL OR l.project_id = ?2)
             AND (?3 IS NULL OR s.list_id = ?3)
           ORDER BY s.name, s.id"#,
        workspace_id,
        project_id,
        list_id,
    )
    .fetch_all(exec)
    .await
}

/// The list's enabled sequences that enroll new subscribers.
pub(crate) async fn on_join_sequences(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    list_id: ListId,
) -> sqlx::Result<Vec<SequenceRow>> {
    sqlx::query_as!(
        SequenceRow,
        r#"SELECT id AS "id: SequenceId", workspace_id AS "workspace_id: WorkspaceId",
                  list_id AS "list_id: ListId", name, trigger, enabled AS "enabled: bool", tracking AS "tracking: bool", goal_id, goal_window_days,
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM mailing_sequences
           WHERE workspace_id = ? AND list_id = ? AND trigger = 'on_join' AND enabled = 1
           ORDER BY id"#,
        workspace_id,
        list_id,
    )
    .fetch_all(exec)
    .await
}

pub(crate) async fn delete_sequence(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: SequenceId,
) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        "DELETE FROM mailing_sequences WHERE workspace_id = ? AND id = ?",
        workspace_id,
        id
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected() == 1)
}

// ---------------------------------------------------------------- steps

/// The sequence's steps in order.
pub(crate) async fn list_steps(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    sequence_id: SequenceId,
) -> sqlx::Result<Vec<StepRow>> {
    sqlx::query_as!(
        StepRow,
        r#"SELECT id AS "id: StepId", workspace_id AS "workspace_id: WorkspaceId",
                  sequence_id AS "sequence_id: SequenceId", position, delay_hours, subject, body_md
           FROM mailing_steps WHERE workspace_id = ? AND sequence_id = ?
           ORDER BY position"#,
        workspace_id,
        sequence_id,
    )
    .fetch_all(exec)
    .await
}

pub(crate) async fn find_step(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: StepId,
) -> sqlx::Result<Option<StepRow>> {
    sqlx::query_as!(
        StepRow,
        r#"SELECT id AS "id: StepId", workspace_id AS "workspace_id: WorkspaceId",
                  sequence_id AS "sequence_id: SequenceId", position, delay_hours, subject, body_md
           FROM mailing_steps WHERE workspace_id = ? AND id = ?"#,
        workspace_id,
        id,
    )
    .fetch_optional(exec)
    .await
}

/// Replaces the sequence's steps with `steps`, in order. Rows whose ID is in
/// `steps` are updated in place, so the deliveries that record which steps
/// an enrollment reached keep pointing at them; the rest are deleted.
pub(crate) async fn set_steps(
    exec: &mut sqlx::SqliteConnection,
    workspace_id: WorkspaceId,
    sequence_id: SequenceId,
    steps: &[StepRow],
) -> sqlx::Result<()> {
    let keep: Vec<StepId> = steps.iter().map(|step| step.id).collect();
    let keep = json_text(&keep)?;
    sqlx::query!(
        "DELETE FROM mailing_steps
         WHERE workspace_id = ? AND sequence_id = ? AND id NOT IN (SELECT value FROM json_each(?))",
        workspace_id,
        sequence_id,
        keep,
    )
    .execute(&mut *exec)
    .await?;
    // Positions are unique per sequence, so kept rows move out of the way
    // before any takes its new place.
    sqlx::query!(
        "UPDATE mailing_steps SET position = -1 - position
         WHERE workspace_id = ? AND sequence_id = ?",
        workspace_id,
        sequence_id,
    )
    .execute(&mut *exec)
    .await?;
    for step in steps {
        sqlx::query!(
            "INSERT INTO mailing_steps (id, workspace_id, sequence_id, position, delay_hours,
                                        subject, body_md)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET position = excluded.position,
                 delay_hours = excluded.delay_hours, subject = excluded.subject,
                 body_md = excluded.body_md
             WHERE mailing_steps.workspace_id = excluded.workspace_id
               AND mailing_steps.sequence_id = excluded.sequence_id",
            step.id,
            workspace_id,
            sequence_id,
            step.position,
            step.delay_hours,
            step.subject,
            step.body_md,
        )
        .execute(&mut *exec)
        .await?;
    }
    Ok(())
}

/// The lowest-position step of the sequence that has no delivery for the
/// enrollment yet: the next one to send.
pub(crate) async fn next_step(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    sequence_id: SequenceId,
    enrollment_id: EnrollmentId,
) -> sqlx::Result<Option<StepRow>> {
    sqlx::query_as!(
        StepRow,
        r#"SELECT id AS "id: StepId", workspace_id AS "workspace_id: WorkspaceId",
                  sequence_id AS "sequence_id: SequenceId", position, delay_hours, subject, body_md
           FROM mailing_steps s
           WHERE workspace_id = ?1 AND sequence_id = ?2
             AND NOT EXISTS (SELECT 1 FROM mailing_deliveries d
                             WHERE d.workspace_id = ?1 AND d.enrollment_id = ?3
                               AND d.step_id = s.id)
           ORDER BY position LIMIT 1"#,
        workspace_id,
        sequence_id,
        enrollment_id,
    )
    .fetch_optional(exec)
    .await
}

// ---------------------------------------------------------------- enrollments

/// Inserts `row` unless the contact is already enrolled in the sequence.
/// True when it was inserted.
pub(crate) async fn insert_enrollment(
    exec: impl SqliteExecutor<'_>,
    row: &EnrollmentRow,
) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        "INSERT OR IGNORE INTO mailing_enrollments
           (id, workspace_id, sequence_id, contact_id, status, next_run_at, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        row.id,
        row.workspace_id,
        row.sequence_id,
        row.contact_id,
        row.status,
        row.next_run_at,
        row.created_at,
        row.updated_at,
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Writes the status and schedule of `row`, matched by workspace and ID.
pub(crate) async fn update_enrollment(
    exec: impl SqliteExecutor<'_>,
    row: &EnrollmentRow,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE mailing_enrollments SET status = ?, next_run_at = ?, updated_at = ?
         WHERE workspace_id = ? AND id = ?",
        row.status,
        row.next_run_at,
        row.updated_at,
        row.workspace_id,
        row.id,
    )
    .execute(exec)
    .await?;
    Ok(())
}

pub(crate) async fn find_enrollment(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: EnrollmentId,
) -> sqlx::Result<Option<EnrollmentRow>> {
    sqlx::query_as!(
        EnrollmentRow,
        r#"SELECT id AS "id: EnrollmentId", workspace_id AS "workspace_id: WorkspaceId",
                  sequence_id AS "sequence_id: SequenceId", contact_id AS "contact_id: ContactId",
                  status, next_run_at AS "next_run_at: UnixMillis",
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM mailing_enrollments WHERE workspace_id = ? AND id = ?"#,
        workspace_id,
        id,
    )
    .fetch_optional(exec)
    .await
}

pub(crate) async fn find_enrollment_view(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: EnrollmentId,
) -> sqlx::Result<Option<EnrollmentView>> {
    sqlx::query_as!(
        EnrollmentView,
        r#"SELECT e.id AS "id: EnrollmentId", e.sequence_id AS "sequence_id: SequenceId",
                  e.contact_id AS "contact_id: ContactId", c.email, e.status,
                  (SELECT COUNT(*) FROM mailing_deliveries d
                   JOIN mailing_steps s ON s.id = d.step_id AND s.sequence_id = e.sequence_id
                   WHERE d.workspace_id = e.workspace_id AND d.enrollment_id = e.id) AS "steps_done!: i64",
                  e.next_run_at AS "next_run_at: UnixMillis",
                  (SELECT v.converted_at FROM mailing_conversions v
                   JOIN mailing_sequences q ON q.id = e.sequence_id AND v.goal_id = q.goal_id
                   WHERE v.enrollment_id = e.id) AS "converted_at: UnixMillis",
                  e.created_at AS "created_at: UnixMillis", e.updated_at AS "updated_at: UnixMillis"
           FROM mailing_enrollments e
           JOIN mailing_contacts c ON c.id = e.contact_id AND c.workspace_id = e.workspace_id
           WHERE e.workspace_id = ? AND e.id = ?"#,
        workspace_id,
        id,
    )
    .fetch_optional(exec)
    .await
}

/// Enrollments of a sequence newest first.
pub(crate) async fn list_enrollments(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    sequence_id: SequenceId,
    filter: &EnrollmentFilter<'_>,
    limit: i64,
) -> sqlx::Result<Vec<EnrollmentView>> {
    sqlx::query_as!(
        EnrollmentView,
        r#"SELECT e.id AS "id: EnrollmentId", e.sequence_id AS "sequence_id: SequenceId",
                  e.contact_id AS "contact_id: ContactId", c.email, e.status,
                  (SELECT COUNT(*) FROM mailing_deliveries d
                   JOIN mailing_steps s ON s.id = d.step_id AND s.sequence_id = e.sequence_id
                   WHERE d.workspace_id = e.workspace_id AND d.enrollment_id = e.id) AS "steps_done!: i64",
                  e.next_run_at AS "next_run_at: UnixMillis",
                  (SELECT v.converted_at FROM mailing_conversions v
                   JOIN mailing_sequences q ON q.id = e.sequence_id AND v.goal_id = q.goal_id
                   WHERE v.enrollment_id = e.id) AS "converted_at: UnixMillis",
                  e.created_at AS "created_at: UnixMillis", e.updated_at AS "updated_at: UnixMillis"
           FROM mailing_enrollments e
           JOIN mailing_contacts c ON c.id = e.contact_id AND c.workspace_id = e.workspace_id
           WHERE e.workspace_id = ?1 AND e.sequence_id = ?2
             AND (?3 IS NULL OR e.status = ?3)
             AND (?4 IS NULL OR e.id < ?4)
             AND (?6 = 0 OR EXISTS (SELECT 1 FROM mailing_conversions v
                                    JOIN mailing_sequences q ON q.id = e.sequence_id
                                    WHERE v.enrollment_id = e.id AND v.goal_id = q.goal_id))
           ORDER BY e.id DESC LIMIT ?5"#,
        workspace_id,
        sequence_id,
        filter.status,
        filter.before,
        limit,
        filter.converted,
    )
    .fetch_all(exec)
    .await
}

pub(crate) async fn enrollment_counts(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    sequence_id: SequenceId,
) -> sqlx::Result<EnrollmentCounts> {
    sqlx::query_as!(
        EnrollmentCounts,
        r#"SELECT COALESCE(SUM(status = 'active'), 0) AS "active!: i64",
                  COALESCE(SUM(status = 'completed'), 0) AS "completed!: i64",
                  COALESCE(SUM(status = 'exited'), 0) AS "exited!: i64",
                  COALESCE(SUM(status = 'unsubscribed'), 0) AS "unsubscribed!: i64"
           FROM mailing_enrollments WHERE workspace_id = ? AND sequence_id = ?"#,
        workspace_id,
        sequence_id,
    )
    .fetch_one(exec)
    .await
}

/// The sequence's active enrollments.
pub(crate) async fn active_enrollments(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    sequence_id: SequenceId,
) -> sqlx::Result<Vec<EnrollmentRow>> {
    sqlx::query_as!(
        EnrollmentRow,
        r#"SELECT id AS "id: EnrollmentId", workspace_id AS "workspace_id: WorkspaceId",
                  sequence_id AS "sequence_id: SequenceId", contact_id AS "contact_id: ContactId",
                  status, next_run_at AS "next_run_at: UnixMillis",
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM mailing_enrollments
           WHERE workspace_id = ? AND sequence_id = ? AND status = 'active'
           ORDER BY id"#,
        workspace_id,
        sequence_id,
    )
    .fetch_all(exec)
    .await
}

/// When the enrollment's newest step mail was queued.
pub(crate) async fn last_step_at(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    enrollment_id: EnrollmentId,
) -> sqlx::Result<Option<UnixMillis>> {
    sqlx::query_scalar!(
        r#"SELECT MAX(created_at) AS "at: UnixMillis" FROM mailing_deliveries
           WHERE workspace_id = ? AND enrollment_id = ?"#,
        workspace_id,
        enrollment_id,
    )
    .fetch_one(exec)
    .await
}

/// Ends the contact's active enrollments as `unsubscribed`.
pub(crate) async fn unsubscribe_enrollments(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    contact_id: ContactId,
    now: UnixMillis,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE mailing_enrollments SET status = 'unsubscribed', next_run_at = NULL, updated_at = ?
         WHERE workspace_id = ? AND contact_id = ? AND status = 'active'",
        now,
        workspace_id,
        contact_id,
    )
    .execute(exec)
    .await?;
    Ok(())
}

// ---------------------------------------------------------------- sequence report

/// A sequence's counts between two instants: `from` inclusive, `to` exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReportTotals {
    pub(crate) started: i64,
    pub(crate) sent: i64,
    pub(crate) failed: i64,
    pub(crate) skipped: i64,
    pub(crate) bounced: i64,
    pub(crate) complained: i64,
    pub(crate) tracked: i64,
    pub(crate) opened: i64,
    pub(crate) clicked: i64,
    pub(crate) converted: i64,
}

/// Counts for the `bucket`th day after `from`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReportDay {
    pub(crate) bucket: i64,
    pub(crate) started: i64,
    pub(crate) sent: i64,
    pub(crate) failed: i64,
    pub(crate) opened: i64,
    pub(crate) clicked: i64,
    pub(crate) converted: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StepReachRow {
    pub(crate) step_id: StepId,
    pub(crate) position: i64,
    pub(crate) subject: String,
    pub(crate) reached: i64,
    pub(crate) sent: i64,
    pub(crate) opened: i64,
    pub(crate) clicked: i64,
    pub(crate) converted: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WaitingRow {
    pub(crate) step_id: StepId,
    pub(crate) waiting: i64,
}

/// Runs started, and step mails by outcome, between `from` and `to`. Sent
/// mail counts by `sent_at`, and bounces and complaints are of that same
/// mail, so their rates stay shares of it. A failure or skip counts by
/// `created_at`, since neither keeps a time of its own.
pub(crate) async fn report_totals(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    sequence_id: SequenceId,
    from: UnixMillis,
    to: UnixMillis,
) -> sqlx::Result<ReportTotals> {
    sqlx::query_as!(
        ReportTotals,
        r#"SELECT
             (SELECT COUNT(*) FROM mailing_enrollments
              WHERE workspace_id = ?1 AND sequence_id = ?2
                AND created_at >= ?3 AND created_at < ?4) AS "started!: i64",
             (SELECT COUNT(*) FROM mailing_enrollments ce
              JOIN mailing_sequences q ON q.id = ce.sequence_id AND q.workspace_id = ?1
              JOIN mailing_conversions v ON v.enrollment_id = ce.id AND v.goal_id = q.goal_id
              WHERE ce.workspace_id = ?1 AND ce.sequence_id = ?2
                AND ce.created_at >= ?3 AND ce.created_at < ?4) AS "converted!: i64",
             COALESCE(SUM(d.status = 'sent' AND d.sent_at >= ?3 AND d.sent_at < ?4), 0) AS "sent!: i64",
             COALESCE(SUM(d.status = 'failed' AND d.created_at >= ?3 AND d.created_at < ?4), 0) AS "failed!: i64",
             COALESCE(SUM(d.status = 'skipped' AND d.created_at >= ?3 AND d.created_at < ?4), 0) AS "skipped!: i64",
             COALESCE(SUM(d.status = 'sent' AND d.sent_at >= ?3 AND d.sent_at < ?4
                          AND d.event = 'bounced'), 0) AS "bounced!: i64",
             COALESCE(SUM(d.status = 'sent' AND d.sent_at >= ?3 AND d.sent_at < ?4
                          AND d.event = 'complained'), 0) AS "complained!: i64",
             COALESCE(SUM(d.status = 'sent' AND d.sent_at >= ?3 AND d.sent_at < ?4
                          AND d.track_token IS NOT NULL), 0) AS "tracked!: i64",
             COALESCE(SUM(d.status = 'sent' AND d.sent_at >= ?3 AND d.sent_at < ?4
                          AND d.opened_at IS NOT NULL), 0) AS "opened!: i64",
             COALESCE(SUM(d.status = 'sent' AND d.sent_at >= ?3 AND d.sent_at < ?4
                          AND d.clicked_at IS NOT NULL), 0) AS "clicked!: i64"
           FROM mailing_enrollments e
           JOIN mailing_deliveries d ON d.enrollment_id = e.id AND d.workspace_id = ?1
           WHERE e.workspace_id = ?1 AND e.sequence_id = ?2 AND d.kind = 'step'"#,
        workspace_id,
        sequence_id,
        from,
        to,
    )
    .fetch_one(exec)
    .await
}

/// Runs started, mails sent and mails failed per day from `from` (a UTC
/// midnight) to `to`. Days with none are left out.
pub(crate) async fn report_days(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    sequence_id: SequenceId,
    from: UnixMillis,
    to: UnixMillis,
) -> sqlx::Result<Vec<ReportDay>> {
    sqlx::query_as!(
        ReportDay,
        r#"SELECT bucket AS "bucket!: i64", SUM(started) AS "started!: i64",
                  SUM(sent) AS "sent!: i64", SUM(failed) AS "failed!: i64",
                  SUM(opened) AS "opened!: i64", SUM(clicked) AS "clicked!: i64",
                  SUM(converted) AS "converted!: i64"
           FROM (
             SELECT (created_at - ?3) / 86400000 AS bucket, 1 AS started, 0 AS sent, 0 AS failed,
                    0 AS opened, 0 AS clicked, 0 AS converted
             FROM mailing_enrollments
             WHERE workspace_id = ?1 AND sequence_id = ?2 AND created_at >= ?3 AND created_at < ?4
             UNION ALL
             SELECT (d.sent_at - ?3) / 86400000, 0, 1, 0, d.opened_at IS NOT NULL,
                    d.clicked_at IS NOT NULL, 0
             FROM mailing_enrollments e
             JOIN mailing_deliveries d ON d.enrollment_id = e.id AND d.workspace_id = ?1
             WHERE e.workspace_id = ?1 AND e.sequence_id = ?2 AND d.kind = 'step'
               AND d.status = 'sent' AND d.sent_at >= ?3 AND d.sent_at < ?4
             UNION ALL
             SELECT (d.created_at - ?3) / 86400000, 0, 0, 1, 0, 0, 0
             FROM mailing_enrollments e
             JOIN mailing_deliveries d ON d.enrollment_id = e.id AND d.workspace_id = ?1
             WHERE e.workspace_id = ?1 AND e.sequence_id = ?2 AND d.kind = 'step'
               AND d.status = 'failed' AND d.created_at >= ?3 AND d.created_at < ?4
             UNION ALL
             SELECT (v.converted_at - ?3) / 86400000, 0, 0, 0, 0, 0, 1
             FROM mailing_enrollments e
             JOIN mailing_sequences q ON q.id = e.sequence_id AND q.workspace_id = ?1
             JOIN mailing_conversions v ON v.enrollment_id = e.id AND v.goal_id = q.goal_id
             WHERE e.workspace_id = ?1 AND e.sequence_id = ?2
               AND v.converted_at >= ?3 AND v.converted_at < ?4
           )
           GROUP BY bucket ORDER BY bucket"#,
        workspace_id,
        sequence_id,
        from,
        to,
    )
    .fetch_all(exec)
    .await
}

/// For each current step, how many runs started between `from` and `to`
/// have a mail for it that was sent, failed or skipped (a queued one hasn't
/// reached anyone yet), and how many of those were sent.
pub(crate) async fn report_reach(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    sequence_id: SequenceId,
    from: UnixMillis,
    to: UnixMillis,
) -> sqlx::Result<Vec<StepReachRow>> {
    sqlx::query_as!(
        StepReachRow,
        r#"SELECT s.id AS "step_id!: StepId", s.position AS "position!: i64", s.subject AS "subject!: String",
             (SELECT COUNT(*) FROM mailing_enrollments e
              JOIN mailing_deliveries d ON d.enrollment_id = e.id AND d.step_id = s.id
              WHERE e.workspace_id = ?1 AND e.sequence_id = ?2 AND d.workspace_id = ?1
                AND d.kind = 'step' AND d.status IN ('sent', 'failed', 'skipped')
                AND e.created_at >= ?3 AND e.created_at < ?4) AS "reached!: i64",
             (SELECT COUNT(*) FROM mailing_enrollments e
              JOIN mailing_deliveries d ON d.enrollment_id = e.id AND d.step_id = s.id
              WHERE e.workspace_id = ?1 AND e.sequence_id = ?2 AND d.workspace_id = ?1
                AND d.kind = 'step' AND d.status = 'sent'
                AND e.created_at >= ?3 AND e.created_at < ?4) AS "sent!: i64",
             (SELECT COUNT(*) FROM mailing_enrollments e
              JOIN mailing_deliveries d ON d.enrollment_id = e.id AND d.step_id = s.id
              WHERE e.workspace_id = ?1 AND e.sequence_id = ?2 AND d.workspace_id = ?1
                AND d.kind = 'step' AND d.status = 'sent' AND d.opened_at IS NOT NULL
                AND e.created_at >= ?3 AND e.created_at < ?4) AS "opened!: i64",
             (SELECT COUNT(*) FROM mailing_enrollments e
              JOIN mailing_deliveries d ON d.enrollment_id = e.id AND d.step_id = s.id
              WHERE e.workspace_id = ?1 AND e.sequence_id = ?2 AND d.workspace_id = ?1
                AND d.kind = 'step' AND d.status = 'sent' AND d.clicked_at IS NOT NULL
                AND e.created_at >= ?3 AND e.created_at < ?4) AS "clicked!: i64",
             (SELECT COUNT(*) FROM mailing_enrollments e
              JOIN mailing_sequences q ON q.id = e.sequence_id AND q.workspace_id = ?1
              JOIN mailing_conversions v ON v.enrollment_id = e.id AND v.goal_id = q.goal_id
              WHERE e.workspace_id = ?1 AND e.sequence_id = ?2 AND v.step_id = s.id
                AND e.created_at >= ?3 AND e.created_at < ?4) AS "converted!: i64"
           FROM mailing_steps s
           WHERE s.workspace_id = ?1 AND s.sequence_id = ?2
           ORDER BY s.position"#,
        workspace_id,
        sequence_id,
        from,
        to,
    )
    .fetch_all(exec)
    .await
}

/// Active runs by the step they wait for: the lowest-position step with no
/// mail for the run, as [`next_step`] picks it.
pub(crate) async fn report_waiting(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    sequence_id: SequenceId,
) -> sqlx::Result<Vec<WaitingRow>> {
    sqlx::query_as!(
        WaitingRow,
        r#"SELECT next AS "step_id!: StepId", COUNT(*) AS "waiting!: i64"
           FROM (
             SELECT (SELECT s.id FROM mailing_steps s
                     WHERE s.workspace_id = ?1 AND s.sequence_id = ?2
                       AND NOT EXISTS (SELECT 1 FROM mailing_deliveries d
                                       WHERE d.workspace_id = ?1 AND d.enrollment_id = e.id
                                         AND d.step_id = s.id)
                     ORDER BY s.position LIMIT 1) AS next
             FROM mailing_enrollments e
             WHERE e.workspace_id = ?1 AND e.sequence_id = ?2 AND e.status = 'active'
           )
           WHERE next IS NOT NULL
           GROUP BY next"#,
        workspace_id,
        sequence_id,
    )
    .fetch_all(exec)
    .await
}

// ---------------------------------------------------------------- conversions

/// Credits a goal that the lower-case `email` reached to every run of the
/// workspace's sequences that name the goal, belong to its project, and
/// started at most their window before it. A run converts once per goal;
/// later conversions keep the first. Each conversion names the step of the
/// run's last mail sent at or before the goal. Returns the runs credited.
pub(crate) async fn insert_conversions(
    exec: impl SqliteExecutor<'_>,
    reached: &GoalReached,
) -> sqlx::Result<u64> {
    let result = sqlx::query!(
        "INSERT OR IGNORE INTO mailing_conversions
           (enrollment_id, goal_id, workspace_id, step_id, converted_at)
         SELECT e.id, q.goal_id, e.workspace_id,
                (SELECT d.step_id FROM mailing_deliveries d
                 WHERE d.workspace_id = ?1 AND d.enrollment_id = e.id AND d.kind = 'step'
                   AND d.status = 'sent' AND d.sent_at <= ?5
                 ORDER BY d.sent_at DESC, d.id DESC LIMIT 1),
                ?5
         FROM mailing_sequences q
         JOIN mailing_lists l ON l.id = q.list_id AND l.workspace_id = ?1
         JOIN mailing_enrollments e ON e.sequence_id = q.id AND e.workspace_id = ?1
         JOIN mailing_contacts c ON c.id = e.contact_id AND c.workspace_id = ?1
         WHERE q.workspace_id = ?1 AND q.goal_id = ?3 AND l.project_id = ?2 AND c.email = ?4
           AND e.created_at <= ?5 AND ?5 < e.created_at + q.goal_window_days * 86400000",
        reached.workspace_id,
        reached.project_id,
        reached.goal_id,
        reached.email,
        reached.at,
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected())
}

// ---------------------------------------------------------------- tracking

/// The parts of a tracked delivery its pixel and redirects need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrackedRow {
    pub(crate) id: DeliveryId,
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) track_links: Option<String>,
    pub(crate) opened_at: Option<UnixMillis>,
    pub(crate) clicked_at: Option<UnixMillis>,
}

/// The delivery a tracking token names. The token is unguessable and
/// arrives before bizkit knows the workspace, so this lookup has no
/// workspace filter; the row gives it.
pub(crate) async fn find_tracked(
    exec: impl SqliteExecutor<'_>,
    token: &str,
) -> sqlx::Result<Option<TrackedRow>> {
    sqlx::query_as!(
        TrackedRow,
        r#"SELECT id AS "id: DeliveryId", workspace_id AS "workspace_id: WorkspaceId", track_links,
                  opened_at AS "opened_at: UnixMillis", clicked_at AS "clicked_at: UnixMillis"
           FROM mailing_deliveries WHERE track_token = ?"#,
        token,
    )
    .fetch_optional(exec)
    .await
}

/// Sets the first open at `at`, unless an earlier hit set it.
pub(crate) async fn record_open(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: DeliveryId,
    at: UnixMillis,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE mailing_deliveries SET opened_at = ?3
         WHERE workspace_id = ?1 AND id = ?2 AND opened_at IS NULL",
        workspace_id,
        id,
        at,
    )
    .execute(exec)
    .await?;
    Ok(())
}

/// Sets the first click at `at`, and the first open too: a reader who
/// clicked opened the mail, even with images off.
pub(crate) async fn record_click(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    id: DeliveryId,
    at: UnixMillis,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE mailing_deliveries
         SET clicked_at = COALESCE(clicked_at, ?3), opened_at = COALESCE(opened_at, ?3)
         WHERE workspace_id = ?1 AND id = ?2 AND clicked_at IS NULL",
        workspace_id,
        id,
        at,
    )
    .execute(exec)
    .await?;
    Ok(())
}

/// Whether `email` (lower case) turned tracking off in the workspace.
pub(crate) async fn tracking_opted_out(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email: &str,
) -> sqlx::Result<bool> {
    let row = sqlx::query_scalar!(
        "SELECT 1 FROM mailing_tracking_optouts WHERE workspace_id = ? AND email = ?",
        workspace_id,
        email,
    )
    .fetch_optional(exec)
    .await?;
    Ok(row.is_some())
}

/// When `email` turned tracking off, if it did.
pub(crate) async fn tracking_optout_at(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email: &str,
) -> sqlx::Result<Option<UnixMillis>> {
    sqlx::query_scalar!(
        r#"SELECT created_at AS "created_at: UnixMillis" FROM mailing_tracking_optouts
           WHERE workspace_id = ? AND email = ?"#,
        workspace_id,
        email,
    )
    .fetch_optional(exec)
    .await
}

/// Turns tracking off for `email`; a second call keeps the first time.
pub(crate) async fn insert_tracking_optout(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email: &str,
    now: UnixMillis,
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT OR IGNORE INTO mailing_tracking_optouts (workspace_id, email, created_at)
         VALUES (?, ?, ?)",
        workspace_id,
        email,
        now,
    )
    .execute(exec)
    .await?;
    Ok(())
}

/// Turns tracking back on for `email`. True when it was off.
pub(crate) async fn delete_tracking_optout(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    email: &str,
) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        "DELETE FROM mailing_tracking_optouts WHERE workspace_id = ? AND email = ?",
        workspace_id,
        email,
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected() > 0)
}
