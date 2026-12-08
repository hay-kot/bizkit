//! The data authorization needs from tenancy, which a later milestone owns.

use std::fmt;

use futures::future::BoxFuture;

use super::Role;
use crate::ids::{ProjectId, UserId, WorkspaceId};

/// Answers the questions the registry asks before it runs a workspace or
/// project operation. Tenancy implements it over the database; until then
/// [`NoTenancy`] stands in.
pub trait AccessLookup: Send + Sync + fmt::Debug + 'static {
    /// The user's role in the workspace, or `None` for a non-member.
    fn role_of(
        &self,
        workspace_id: WorkspaceId,
        user_id: UserId,
    ) -> BoxFuture<'_, anyhow::Result<Option<Role>>>;

    /// True when the project exists and belongs to the workspace.
    fn project_in_workspace(
        &self,
        project_id: ProjectId,
        workspace_id: WorkspaceId,
    ) -> BoxFuture<'_, anyhow::Result<bool>>;

    /// True unless an admin turned `module` off in the workspace.
    fn feature_enabled(
        &self,
        workspace_id: WorkspaceId,
        module: &str,
    ) -> BoxFuture<'_, anyhow::Result<bool>>;
}

/// No memberships, no projects and every feature on: what an app knows
/// before tenancy exists.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoTenancy;

impl AccessLookup for NoTenancy {
    fn role_of(
        &self,
        _workspace_id: WorkspaceId,
        _user_id: UserId,
    ) -> BoxFuture<'_, anyhow::Result<Option<Role>>> {
        Box::pin(async { Ok(None) })
    }

    fn project_in_workspace(
        &self,
        _project_id: ProjectId,
        _workspace_id: WorkspaceId,
    ) -> BoxFuture<'_, anyhow::Result<bool>> {
        Box::pin(async { Ok(false) })
    }

    fn feature_enabled(
        &self,
        _workspace_id: WorkspaceId,
        _module: &str,
    ) -> BoxFuture<'_, anyhow::Result<bool>> {
        Box::pin(async { Ok(true) })
    }
}

#[cfg(any(test, feature = "test-hooks"))]
pub use self::fake::FakeAccess;

#[cfg(any(test, feature = "test-hooks"))]
mod fake {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use super::{AccessLookup, BoxFuture, ProjectId, Role, UserId, WorkspaceId};

    #[derive(Debug, Default)]
    struct State {
        members: BTreeMap<(WorkspaceId, UserId), Role>,
        projects: BTreeMap<ProjectId, WorkspaceId>,
        disabled: BTreeSet<(WorkspaceId, String)>,
    }

    /// An [`AccessLookup`] that tests fill in and change while an app runs.
    #[derive(Debug, Default)]
    pub struct FakeAccess {
        state: Mutex<State>,
    }

    impl FakeAccess {
        fn state(&self) -> MutexGuard<'_, State> {
            self.state.lock().unwrap_or_else(PoisonError::into_inner)
        }

        /// Makes `user_id` a member of the workspace with `role`.
        pub fn add_member(&self, workspace_id: WorkspaceId, user_id: UserId, role: Role) {
            self.state().members.insert((workspace_id, user_id), role);
        }

        /// Puts the project in the workspace.
        pub fn add_project(&self, workspace_id: WorkspaceId, project_id: ProjectId) {
            self.state().projects.insert(project_id, workspace_id);
        }

        /// Turns the module's feature off in the workspace.
        pub fn disable_feature(&self, workspace_id: WorkspaceId, module: &str) {
            self.state().disabled.insert((workspace_id, module.to_owned()));
        }

        /// Turns the module's feature back on in the workspace.
        pub fn enable_feature(&self, workspace_id: WorkspaceId, module: &str) {
            self.state().disabled.remove(&(workspace_id, module.to_owned()));
        }
    }

    impl AccessLookup for FakeAccess {
        fn role_of(
            &self,
            workspace_id: WorkspaceId,
            user_id: UserId,
        ) -> BoxFuture<'_, anyhow::Result<Option<Role>>> {
            let role = self.state().members.get(&(workspace_id, user_id)).copied();
            Box::pin(async move { Ok(role) })
        }

        fn project_in_workspace(
            &self,
            project_id: ProjectId,
            workspace_id: WorkspaceId,
        ) -> BoxFuture<'_, anyhow::Result<bool>> {
            let found = self.state().projects.get(&project_id) == Some(&workspace_id);
            Box::pin(async move { Ok(found) })
        }

        fn feature_enabled(
            &self,
            workspace_id: WorkspaceId,
            module: &str,
        ) -> BoxFuture<'_, anyhow::Result<bool>> {
            let on = !self.state().disabled.contains(&(workspace_id, module.to_owned()));
            Box::pin(async move { Ok(on) })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn no_tenancy_knows_nobody_and_turns_everything_on() {
        let (workspace, user, project) = (WorkspaceId::new(), UserId::new(), ProjectId::new());
        assert_eq!(NoTenancy.role_of(workspace, user).await.unwrap(), None, "no members");
        assert!(!NoTenancy.project_in_workspace(project, workspace).await.unwrap(), "no projects");
        assert!(NoTenancy.feature_enabled(workspace, "forms").await.unwrap(), "features on");
    }

    #[tokio::test]
    async fn the_fake_follows_what_tests_tell_it() {
        let (workspace, user, project) = (WorkspaceId::new(), UserId::new(), ProjectId::new());
        let fake = FakeAccess::default();
        fake.add_member(workspace, user, Role::Member);
        fake.add_project(workspace, project);
        assert_eq!(fake.role_of(workspace, user).await.unwrap(), Some(Role::Member), "member");
        assert!(fake.project_in_workspace(project, workspace).await.unwrap(), "project");
        assert!(
            !fake.project_in_workspace(project, WorkspaceId::new()).await.unwrap(),
            "project in another workspace"
        );
        fake.disable_feature(workspace, "forms");
        assert!(!fake.feature_enabled(workspace, "forms").await.unwrap(), "off");
        assert!(fake.feature_enabled(workspace, "feeds").await.unwrap(), "other module on");
        fake.enable_feature(workspace, "forms");
        assert!(fake.feature_enabled(workspace, "forms").await.unwrap(), "back on");
    }
}
