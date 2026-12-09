//! Form rows.

use anyhow::Context as _;
use bizkit_core::db::{Db, ProjectScope, WorkspaceScope};
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::time::UnixMillis;
use sqlx::SqliteConnection;

use crate::domain::{BotCheck, FieldDef, FormId, StoredForm, new_challenge_key, new_public_key};

/// How often a new key is drawn again when it collides. A collision of
/// 128-bit keys means a broken random source, so a few tries are plenty.
const KEY_ATTEMPTS: usize = 3;

/// A form to create.
#[derive(Debug)]
pub(crate) struct NewForm<'a> {
    pub name: &'a str,
    pub enabled: bool,
    pub redirect_url: Option<&'a str>,
    pub fields: &'a [FieldDef],
    pub bot_check: BotCheck,
    pub min_fill_ms: u32,
}

/// Changes to a form. `None` leaves a field alone; an empty `redirect_url`
/// clears it.
#[derive(Debug, Default)]
pub(crate) struct FormPatch<'a> {
    pub name: Option<&'a str>,
    pub enabled: Option<bool>,
    pub redirect_url: Option<&'a str>,
    pub fields: Option<&'a [FieldDef]>,
    pub bot_check: Option<BotCheck>,
    pub min_fill_ms: Option<u32>,
}

/// A form row before its JSON and enum columns are decoded.
struct FormRow {
    id: FormId,
    project_id: ProjectId,
    public_key: String,
    name: String,
    enabled: bool,
    fields: String,
    bot_check: String,
    min_fill_ms: i64,
    redirect_url: Option<String>,
    challenge_key: Option<String>,
    created_at: UnixMillis,
    updated_at: UnixMillis,
}

impl FormRow {
    fn into_stored(self) -> anyhow::Result<(StoredForm, ProjectId)> {
        let bot_check = BotCheck::parse(&self.bot_check)
            .ok_or_else(|| anyhow::anyhow!("a stored form has bot_check {}", self.bot_check))?;
        let fields =
            serde_json::from_str(&self.fields).context("decoding the fields of a stored form")?;
        let form = StoredForm {
            id: self.id,
            public_key: self.public_key,
            name: self.name,
            enabled: self.enabled,
            redirect_url: self.redirect_url,
            fields,
            bot_check,
            min_fill_ms: u32::try_from(self.min_fill_ms).unwrap_or_default(),
            challenge_key: self.challenge_key,
            created_at: self.created_at,
            updated_at: self.updated_at,
        };
        Ok((form, self.project_id))
    }
}

pub(crate) async fn list_forms(db: &Db, scope: &ProjectScope) -> anyhow::Result<Vec<StoredForm>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let rows = sqlx::query_as!(
        FormRow,
        r#"SELECT id AS "id: FormId", project_id AS "project_id: ProjectId", public_key, name,
                  enabled AS "enabled: bool", fields, bot_check, min_fill_ms, redirect_url,
                  challenge_key, created_at AS "created_at: UnixMillis",
                  updated_at AS "updated_at: UnixMillis"
           FROM forms WHERE workspace_id = ? AND project_id = ?
           ORDER BY name COLLATE NOCASE, id"#,
        workspace_id,
        project_id
    )
    .fetch_all(db.read())
    .await?;
    rows.into_iter().map(|row| row.into_stored().map(|(form, _)| form)).collect()
}

pub(crate) async fn get_form(
    db: &Db,
    scope: &ProjectScope,
    id: FormId,
) -> anyhow::Result<Option<StoredForm>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let row = sqlx::query_as!(
        FormRow,
        r#"SELECT id AS "id: FormId", project_id AS "project_id: ProjectId", public_key, name,
                  enabled AS "enabled: bool", fields, bot_check, min_fill_ms, redirect_url,
                  challenge_key, created_at AS "created_at: UnixMillis",
                  updated_at AS "updated_at: UnixMillis"
           FROM forms WHERE workspace_id = ? AND project_id = ? AND id = ?"#,
        workspace_id,
        project_id,
        id
    )
    .fetch_optional(db.read())
    .await?;
    row.map(|row| row.into_stored().map(|(form, _)| form)).transpose()
}

/// The forms of the workspace among `ids`, with their project.
pub(crate) async fn find_forms(
    db: &Db,
    scope: &WorkspaceScope,
    ids: &[FormId],
) -> anyhow::Result<Vec<(StoredForm, ProjectId)>> {
    let workspace_id = scope.workspace_id();
    let mut found = Vec::with_capacity(ids.len());
    for id in ids {
        let row = sqlx::query_as!(
            FormRow,
            r#"SELECT id AS "id: FormId", project_id AS "project_id: ProjectId", public_key, name,
                      enabled AS "enabled: bool", fields, bot_check, min_fill_ms, redirect_url,
                      challenge_key, created_at AS "created_at: UnixMillis",
                      updated_at AS "updated_at: UnixMillis"
               FROM forms WHERE workspace_id = ? AND id = ?"#,
            workspace_id,
            id
        )
        .fetch_optional(db.read())
        .await?;
        if let Some(row) = row {
            found.push(row.into_stored()?);
        }
    }
    Ok(found)
}

/// Who owns the form a public key names.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PublicForm {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub id: FormId,
}

/// The enabled form behind a public key, in any workspace: the key arrives
/// before the workspace is known, so the owner comes from the row.
pub(crate) async fn find_by_public_key(
    db: &Db,
    public_key: &str,
) -> sqlx::Result<Option<PublicForm>> {
    sqlx::query_as!(
        PublicForm,
        r#"-- unscoped: public key lookup, the owner comes from the row it finds
           SELECT id AS "id: FormId", workspace_id AS "workspace_id: WorkspaceId",
                  project_id AS "project_id: ProjectId"
           FROM forms WHERE public_key = ? AND enabled = 1"#,
        public_key
    )
    .fetch_optional(db.read())
    .await
}

pub(crate) async fn create_form(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    new: &NewForm<'_>,
    now: UnixMillis,
) -> anyhow::Result<FormId> {
    let id = FormId::new();
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let fields = serde_json::to_string(new.fields)?;
    let bot_check = new.bot_check.as_str();
    let challenge_key = new_challenge_key();
    for _ in 0..KEY_ATTEMPTS {
        let public_key = new_public_key();
        let inserted = sqlx::query!(
            "INSERT INTO forms (id, workspace_id, project_id, public_key, name, enabled,
                                fields, bot_check, min_fill_ms, redirect_url, challenge_key,
                                created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            id,
            workspace_id,
            project_id,
            public_key,
            new.name,
            new.enabled,
            fields,
            bot_check,
            new.min_fill_ms,
            new.redirect_url,
            challenge_key,
            now,
            now
        )
        .execute(&mut *conn)
        .await;
        match inserted {
            Ok(_) => return Ok(id),
            Err(sqlx::Error::Database(err)) if err.is_unique_violation() => {}
            Err(err) => return Err(err.into()),
        }
    }
    anyhow::bail!("no unique public key after {KEY_ATTEMPTS} tries")
}

/// False when the project has no such form.
pub(crate) async fn update_form(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    id: FormId,
    patch: &FormPatch<'_>,
    now: UnixMillis,
) -> anyhow::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let fields = patch.fields.map(serde_json::to_string).transpose()?;
    let bot_check = patch.bot_check.map(BotCheck::as_str);
    let set_redirect = patch.redirect_url.is_some();
    let redirect_url = patch.redirect_url.filter(|url| !url.is_empty());
    let updated = sqlx::query!(
        "UPDATE forms
         SET name = COALESCE(?, name),
             enabled = COALESCE(?, enabled),
             redirect_url = CASE WHEN ? THEN ? ELSE redirect_url END,
             fields = COALESCE(?, fields),
             bot_check = COALESCE(?, bot_check),
             min_fill_ms = COALESCE(?, min_fill_ms),
             updated_at = ?
         WHERE workspace_id = ? AND project_id = ? AND id = ?",
        patch.name,
        patch.enabled,
        set_redirect,
        redirect_url,
        fields,
        bot_check,
        patch.min_fill_ms,
        now,
        workspace_id,
        project_id,
        id
    )
    .execute(conn)
    .await?;
    Ok(updated.rows_affected() > 0)
}

/// False when the project has no such form. Its submissions go with it.
pub(crate) async fn delete_form(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    id: FormId,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let deleted = sqlx::query!(
        "DELETE FROM forms WHERE workspace_id = ? AND project_id = ? AND id = ?",
        workspace_id,
        project_id,
        id
    )
    .execute(conn)
    .await?;
    Ok(deleted.rows_affected() > 0)
}
