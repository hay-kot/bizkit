//! The access check that HTTP, MCP and raw routes share.

use anyhow::Context as _;

use super::{Access, AccessLookup, Level, Principal};
use crate::db::{ProjectScope, WorkspaceScope};
use crate::error::ApiError;
use crate::ids::{ProjectId, WorkspaceId};

/// Who registered an operation. A module's operations answer 403 while an
/// admin has the module's feature off; core's always run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Owner {
    Core,
    Module(&'static str),
}

impl Owner {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Module(name) => name,
        }
    }
}

/// The IDs a request names, still as text.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct RawIds<'a> {
    pub(crate) workspace_id: Option<&'a str>,
    pub(crate) project_id: Option<&'a str>,
}

/// The scopes a passed check hands to the operation.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Scopes {
    pub(crate) workspace: Option<WorkspaceScope>,
    pub(crate) project: Option<ProjectScope>,
}

/// Checks `principal` against `access`, in this order:
///
/// 1. No principal on a non-public operation: [`ApiError::Unauthenticated`].
/// 2. An ID that doesn't parse, a user who isn't a member, a token of another
///    workspace, or a project outside the workspace: [`ApiError::NotFound`],
///    so callers can't tell a missing resource from one they may not see.
/// 3. A level the caller doesn't hold: [`ApiError::Forbidden`].
/// 4. A module whose feature is off in the workspace: [`ApiError::Forbidden`].
pub(crate) async fn authorize(
    lookup: &dyn AccessLookup,
    access: Access,
    owner: Owner,
    principal: Option<&Principal>,
    ids: RawIds<'_>,
) -> Result<Scopes, ApiError> {
    let level = match access {
        Access::Public => return Ok(Scopes::default()),
        Access::User => {
            return match principal {
                Some(Principal::User(_)) => Ok(Scopes::default()),
                Some(Principal::Token(_)) | None => Err(ApiError::Unauthenticated),
            };
        }
        Access::Workspace(level) | Access::Project(level) => level,
    };
    let Some(principal) = principal else { return Err(ApiError::Unauthenticated) };
    let workspace_id: WorkspaceId =
        ids.workspace_id.unwrap_or_default().parse().map_err(|_| ApiError::NotFound)?;

    let granted = match principal {
        Principal::User(user) => {
            let role = lookup
                .role_of(workspace_id, user.user_id)
                .await
                .context("looking up the membership")?
                .ok_or(ApiError::NotFound)?;
            role.grants(level)
        }
        Principal::Token(token) if token.workspace_id == workspace_id => token.level.grants(level),
        Principal::Token(_) => return Err(ApiError::NotFound),
    };

    let mut scopes = Scopes { workspace: Some(WorkspaceScope::new(workspace_id)), project: None };
    if matches!(access, Access::Project(_)) {
        let project_id: ProjectId =
            ids.project_id.unwrap_or_default().parse().map_err(|_| ApiError::NotFound)?;
        let belongs = lookup
            .project_in_workspace(project_id, workspace_id)
            .await
            .context("looking up the project")?;
        if !belongs {
            return Err(ApiError::NotFound);
        }
        scopes.project = Some(ProjectScope::new(workspace_id, project_id));
    }

    if !granted {
        return Err(ApiError::Forbidden(format!("{} access needed", level.as_str())));
    }
    if let Owner::Module(module) = owner
        && !feature_enabled(lookup, workspace_id, module).await?
    {
        return Err(feature_off(module));
    }
    Ok(scopes)
}

/// The workspace and project IDs a raw route's path names, still as text.
#[derive(Debug, Clone, Copy)]
pub struct PathIds<'a> {
    /// The `{workspace_id}` path value.
    pub workspace_id: &'a str,
    /// The `{project_id}` path value.
    pub project_id: &'a str,
}

/// The access check for a module's raw route (`ModuleContext::routes`) on
/// one project.
///
/// It is the check a `Project(level)` operation of `module` gets, with the
/// same errors in the same order. It returns the scope the caller may use.
///
/// # Errors
///
/// [`ApiError::Unauthenticated`] without a principal, [`ApiError::NotFound`]
/// for unknown or foreign IDs, [`ApiError::Forbidden`] for a missing level
/// or a feature that is off.
pub async fn authorize_project_route(
    lookup: &dyn AccessLookup,
    module: &'static str,
    level: Level,
    principal: Option<&Principal>,
    ids: PathIds<'_>,
) -> Result<ProjectScope, ApiError> {
    let ids = RawIds { workspace_id: Some(ids.workspace_id), project_id: Some(ids.project_id) };
    let scopes =
        authorize(lookup, Access::Project(level), Owner::Module(module), principal, ids).await?;
    scopes.project.ok_or_else(|| {
        ApiError::Internal(anyhow::anyhow!("a project check returned no project scope"))
    })
}

/// The 403 for a module that is off in the workspace.
pub(crate) fn feature_off(module: &str) -> ApiError {
    ApiError::Forbidden(format!("the {module} feature is off in this workspace"))
}

pub(crate) async fn feature_enabled(
    lookup: &dyn AccessLookup,
    workspace_id: WorkspaceId,
    module: &str,
) -> Result<bool, ApiError> {
    Ok(lookup
        .feature_enabled(workspace_id, module)
        .await
        .context("looking up the module feature")?)
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;

    use super::*;
    use crate::ids::{SessionId, TokenId, UserId};
    use crate::ops::{FakeAccess, Level, Role, TokenLevel, TokenPrincipal, UserPrincipal};

    struct World {
        access: FakeAccess,
        workspace: WorkspaceId,
        other_workspace: WorkspaceId,
        project: ProjectId,
        callers: Vec<(&'static str, Principal)>,
    }

    fn world() -> World {
        let access = FakeAccess::default();
        let (workspace, other_workspace) = (WorkspaceId::new(), WorkspaceId::new());
        let project = ProjectId::new();
        access.add_project(workspace, project);
        let user = |name: &str| UserPrincipal {
            user_id: UserId::new(),
            email: format!("{name}@x.y"),
            session_id: SessionId::new(),
        };
        let (admin, member) = (user("admin"), user("member"));
        access.add_member(workspace, admin.user_id, Role::Admin);
        access.add_member(workspace, member.user_id, Role::Member);
        let token = |workspace_id, level| {
            Principal::Token(TokenPrincipal { token_id: TokenId::new(), workspace_id, level })
        };
        let callers = vec![
            ("admin", Principal::User(admin)),
            ("member", Principal::User(member)),
            ("stranger", Principal::User(user("stranger"))),
            ("read token", token(workspace, TokenLevel::Read)),
            ("write token", token(workspace, TokenLevel::Write)),
            ("other token", token(other_workspace, TokenLevel::Write)),
        ];
        World { access, workspace, other_workspace, project, callers }
    }

    async fn status(
        world: &World,
        access: Access,
        owner: Owner,
        caller: Option<&Principal>,
        ids: RawIds<'_>,
    ) -> u16 {
        match authorize(&world.access, access, owner, caller, ids).await {
            Ok(_) => StatusCode::OK.as_u16(),
            Err(err) => err.code().status().as_u16(),
        }
    }

    #[tokio::test]
    async fn the_matrix() {
        let world = world();
        let (ws, project) = (world.workspace.to_string(), world.project.to_string());
        let ids = RawIds { workspace_id: Some(&ws), project_id: Some(&project) };
        let owner = Owner::Module("widgets");
        let mut rows = Vec::new();
        for access in [
            Access::Workspace(Level::Read),
            Access::Workspace(Level::Write),
            Access::Workspace(Level::Admin),
            Access::Project(Level::Read),
            Access::Project(Level::Write),
            Access::Project(Level::Admin),
        ] {
            let mut cells = vec![format!("{:<16}", access.to_string())];
            for (name, caller) in &world.callers {
                let code = status(&world, access, owner, Some(caller), ids).await;
                cells.push(format!("{name}={code}"));
            }
            cells.push(format!("anonymous={}", status(&world, access, owner, None, ids).await));
            let line = cells.join(" ");
            rows.push(line);
        }
        insta::assert_snapshot!(rows.join("\n"), @r"
        workspace:read   admin=200 member=200 stranger=404 read token=200 write token=200 other token=404 anonymous=401
        workspace:write  admin=200 member=200 stranger=404 read token=403 write token=200 other token=404 anonymous=401
        workspace:admin  admin=200 member=403 stranger=404 read token=403 write token=403 other token=404 anonymous=401
        project:read     admin=200 member=200 stranger=404 read token=200 write token=200 other token=404 anonymous=401
        project:write    admin=200 member=200 stranger=404 read token=403 write token=200 other token=404 anonymous=401
        project:admin    admin=200 member=403 stranger=404 read token=403 write token=403 other token=404 anonymous=401
        ");
    }

    #[tokio::test]
    async fn unparsable_ids_and_foreign_projects_are_404() {
        let world = world();
        let admin = &world.callers[0].1;
        let (ws, project) = (world.workspace.to_string(), world.project.to_string());
        let other = world.other_workspace.to_string();
        let access = Access::Project(Level::Read);
        let owner = Owner::Core;
        let cases = [
            ("bad workspace", RawIds { workspace_id: Some("nope"), project_id: Some(&project) }),
            ("no workspace", RawIds { workspace_id: None, project_id: Some(&project) }),
            ("bad project", RawIds { workspace_id: Some(&ws), project_id: Some("nope") }),
            ("no project", RawIds { workspace_id: Some(&ws), project_id: None }),
            (
                "unknown project",
                RawIds { workspace_id: Some(&ws), project_id: Some(&ProjectId::new().to_string()) },
            ),
            (
                "not a member there",
                RawIds { workspace_id: Some(&other), project_id: Some(&project) },
            ),
        ];
        for (name, ids) in cases {
            assert_eq!(status(&world, access, owner, Some(admin), ids).await, 404, "{name}");
        }
    }

    #[tokio::test]
    async fn a_token_in_another_workspace_gets_404_before_the_level_check() {
        let world = world();
        let other_token = &world.callers[5].1;
        let ws = world.workspace.to_string();
        let ids = RawIds { workspace_id: Some(&ws), project_id: None };
        assert_eq!(
            status(&world, Access::Workspace(Level::Admin), Owner::Core, Some(other_token), ids)
                .await,
            404,
            "404, not 403"
        );
    }

    #[tokio::test]
    async fn modules_answer_403_while_their_feature_is_off_but_core_does_not() {
        let world = world();
        world.access.disable_feature(world.workspace, "widgets");
        let admin = &world.callers[0].1;
        let (ws, project) = (world.workspace.to_string(), world.project.to_string());
        let ids = RawIds { workspace_id: Some(&ws), project_id: Some(&project) };
        let access = Access::Project(Level::Read);

        let err = authorize(&world.access, access, Owner::Module("widgets"), Some(admin), ids)
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "the widgets feature is off in this workspace", "message");
        assert_eq!(err.code().status(), StatusCode::FORBIDDEN, "status");
        assert_eq!(
            status(&world, access, Owner::Module("gadgets"), Some(admin), ids).await,
            200,
            "other module"
        );
        assert_eq!(status(&world, access, Owner::Core, Some(admin), ids).await, 200, "core");
    }

    #[tokio::test]
    async fn level_failures_beat_feature_failures_and_non_members_see_neither() {
        let world = world();
        world.access.disable_feature(world.workspace, "widgets");
        let (ws, project) = (world.workspace.to_string(), world.project.to_string());
        let ids = RawIds { workspace_id: Some(&ws), project_id: Some(&project) };
        let owner = Owner::Module("widgets");
        let access = Access::Project(Level::Admin);
        let stranger = &world.callers[2].1;
        assert_eq!(status(&world, access, owner, Some(stranger), ids).await, 404, "stranger");
        let member = &world.callers[1].1;
        let err = authorize(&world.access, access, owner, Some(member), ids).await.unwrap_err();
        assert_eq!(err.to_string(), "admin access needed", "level first");
    }

    #[tokio::test]
    async fn scopes_carry_the_checked_ids() {
        let world = world();
        let admin = &world.callers[0].1;
        let (ws, project) = (world.workspace.to_string(), world.project.to_string());
        let ids = RawIds { workspace_id: Some(&ws), project_id: Some(&project) };
        let scopes =
            authorize(&world.access, Access::Project(Level::Read), Owner::Core, Some(admin), ids)
                .await
                .unwrap();
        assert_eq!(scopes.project.map(|s| s.project_id()), Some(world.project), "project");
        assert_eq!(scopes.workspace.map(|s| s.workspace_id()), Some(world.workspace), "workspace");
        let workspace_only =
            authorize(&world.access, Access::Workspace(Level::Read), Owner::Core, Some(admin), ids)
                .await
                .unwrap();
        assert!(workspace_only.project.is_none(), "a workspace op gets no project scope");
    }

    #[tokio::test]
    async fn user_access_wants_a_session() {
        let world = world();
        let ids = RawIds::default();
        let admin = &world.callers[0].1;
        let token = &world.callers[4].1;
        assert_eq!(status(&world, Access::User, Owner::Core, Some(admin), ids).await, 200, "user");
        assert_eq!(status(&world, Access::User, Owner::Core, Some(token), ids).await, 401, "token");
        assert_eq!(status(&world, Access::User, Owner::Core, None, ids).await, 401, "anonymous");
        assert_eq!(status(&world, Access::Public, Owner::Core, None, ids).await, 200, "public");
    }
}
