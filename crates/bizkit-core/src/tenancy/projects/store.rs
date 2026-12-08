//! Project queries. Every one filters on the scope's workspace.

use anyhow::Context as _;
use sqlx::SqliteConnection;

use super::domain::Project;
use crate::db::{Db, ProjectScope, WorkspaceScope};
use crate::ids::ProjectId;
use crate::tenancy::slug;
use crate::time::UnixMillis;

pub(super) async fn list(db: &Db, scope: &WorkspaceScope) -> sqlx::Result<Vec<Project>> {
    let workspace_id = scope.workspace_id();
    sqlx::query_as!(
        Project,
        r#"SELECT id AS "id: ProjectId", slug, name, created_at AS "created_at: UnixMillis"
           FROM projects WHERE workspace_id = ?
           ORDER BY name COLLATE NOCASE, id"#,
        workspace_id
    )
    .fetch_all(db.read())
    .await
}

pub(super) async fn get(db: &Db, scope: &ProjectScope) -> sqlx::Result<Option<Project>> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query_as!(
        Project,
        r#"SELECT id AS "id: ProjectId", slug, name, created_at AS "created_at: UnixMillis"
           FROM projects WHERE workspace_id = ? AND id = ?"#,
        workspace_id,
        project_id
    )
    .fetch_optional(db.read())
    .await
}

async fn slug_taken(
    conn: &mut SqliteConnection,
    scope: &WorkspaceScope,
    candidate: &str,
    except: Option<ProjectId>,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM projects WHERE workspace_id = ? AND slug = ? AND id IS NOT ?) AS "taken: bool""#,
        workspace_id,
        candidate,
        except
    )
    .fetch_one(conn)
    .await
}

/// Creates a project. With `slug` given, `None` means it is taken; without
/// one, a free slug is made from the name.
pub(super) async fn create(
    conn: &mut SqliteConnection,
    scope: &WorkspaceScope,
    name: &str,
    slug: Option<&str>,
    now: UnixMillis,
) -> anyhow::Result<Option<Project>> {
    let chosen = if let Some(slug) = slug {
        if slug_taken(conn, scope, slug, None).await? {
            return Ok(None);
        }
        slug.to_owned()
    } else {
        let base = slug::from_name(name, "project");
        let mut free = None;
        for candidate in slug::candidates(&base).take(1000) {
            if !slug_taken(conn, scope, &candidate, None).await? {
                free = Some(candidate);
                break;
            }
        }
        free.context("no free project slug")?
    };
    let id = ProjectId::new();
    let workspace_id = scope.workspace_id();
    sqlx::query!(
        "INSERT INTO projects (id, workspace_id, slug, name, created_at) VALUES (?, ?, ?, ?, ?)",
        id,
        workspace_id,
        chosen,
        name,
        now
    )
    .execute(conn)
    .await?;
    Ok(Some(Project { id, slug: chosen, name: name.to_owned(), created_at: now }))
}

/// Changes the name and, when given, the slug. False when the slug is taken.
pub(super) async fn update(
    conn: &mut SqliteConnection,
    scope: &ProjectScope,
    name: Option<&str>,
    new_slug: Option<&str>,
) -> sqlx::Result<bool> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    if let Some(new_slug) = new_slug
        && slug_taken(conn, &scope.workspace(), new_slug, Some(project_id)).await?
    {
        return Ok(false);
    }
    sqlx::query!(
        "UPDATE projects SET name = COALESCE(?, name), slug = COALESCE(?, slug)
         WHERE workspace_id = ? AND id = ?",
        name,
        new_slug,
        workspace_id,
        project_id
    )
    .execute(conn)
    .await?;
    Ok(true)
}

pub(super) async fn delete(conn: &mut SqliteConnection, scope: &ProjectScope) -> sqlx::Result<()> {
    let workspace_id = scope.workspace_id();
    let project_id = scope.project_id();
    sqlx::query!(
        "DELETE FROM projects WHERE workspace_id = ? AND id = ?",
        workspace_id,
        project_id
    )
    .execute(conn)
    .await?;
    Ok(())
}
