//! Form rows.

use bizkit_core::db::{Db, ProjectScope, WorkspaceScope};
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::time::UnixMillis;
use sqlx::SqliteConnection;

use crate::domain::{FormId, StoredForm, new_public_key};

/// How often a new key is drawn again when it collides. A collision of
/// 128-bit keys means a broken random source, so a few tries are plenty.
const KEY_ATTEMPTS: usize = 3;

/// A form to create.
#[derive(Debug)]
pub(crate) struct NewForm<'a> {
    pub name: &'a str,
    pub enabled: bool,
    pub redirect_url: Option<&'a str>,
}

/// Changes to a form. `None` leaves a field alone; an empty `redirect_url`
/// clears it.
#[derive(Debug, Default)]
pub(crate) struct FormPatch<'a> {
    pub name: Option<&'a str>,
    pub enabled: Option<bool>,
    pub redirect_url: Option<&'a str>,
}

pub(crate) async fn list_forms(db: &Db, scope: &ProjectScope) -> sqlx::Result<Vec<StoredForm>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_as!(
        StoredForm,
        r#"SELECT id AS "id: FormId", public_key, name, enabled AS "enabled: bool", redirect_url,
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM forms WHERE workspace_id = ? AND project_id = ?
           ORDER BY name COLLATE NOCASE, id"#,
        workspace_id,
        project_id
    )
    .fetch_all(db.read())
    .await
}

pub(crate) async fn get_form(
    db: &Db,
    scope: &ProjectScope,
    id: FormId,
) -> sqlx::Result<Option<StoredForm>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_as!(
        StoredForm,
        r#"SELECT id AS "id: FormId", public_key, name, enabled AS "enabled: bool", redirect_url,
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM forms WHERE workspace_id = ? AND project_id = ? AND id = ?"#,
        workspace_id,
        project_id,
        id
    )
    .fetch_optional(db.read())
    .await
}

/// The forms of the workspace among `ids`, with their project.
pub(crate) async fn find_forms(
    db: &Db,
    scope: &WorkspaceScope,
    ids: &[FormId],
) -> sqlx::Result<Vec<(StoredForm, ProjectId)>> {
    let workspace_id = scope.workspace_id();
    let mut found = Vec::with_capacity(ids.len());
    for id in ids {
        let row = sqlx::query!(
            r#"SELECT id AS "id: FormId", project_id AS "project_id: ProjectId", public_key, name,
                      enabled AS "enabled: bool", redirect_url,
                      created_at AS "created_at: UnixMillis",
                      updated_at AS "updated_at: UnixMillis"
               FROM forms WHERE workspace_id = ? AND id = ?"#,
            workspace_id,
            id
        )
        .fetch_optional(db.read())
        .await?;
        if let Some(row) = row {
            let form = StoredForm {
                id: row.id,
                public_key: row.public_key,
                name: row.name,
                enabled: row.enabled,
                redirect_url: row.redirect_url,
                created_at: row.created_at,
                updated_at: row.updated_at,
            };
            found.push((form, row.project_id));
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
    for _ in 0..KEY_ATTEMPTS {
        let public_key = new_public_key();
        let inserted = sqlx::query!(
            "INSERT INTO forms (id, workspace_id, project_id, public_key, name, enabled,
                                redirect_url, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            id,
            workspace_id,
            project_id,
            public_key,
            new.name,
            new.enabled,
            new.redirect_url,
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
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    let set_redirect = patch.redirect_url.is_some();
    let redirect_url = patch.redirect_url.filter(|url| !url.is_empty());
    let updated = sqlx::query!(
        "UPDATE forms
         SET name = COALESCE(?, name),
             enabled = COALESCE(?, enabled),
             redirect_url = CASE WHEN ? THEN ? ELSE redirect_url END,
             updated_at = ?
         WHERE workspace_id = ? AND project_id = ? AND id = ?",
        patch.name,
        patch.enabled,
        set_redirect,
        redirect_url,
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
