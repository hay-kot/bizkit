//! A workspace with an admin, a member and an outsider, shared by the
//! tenancy tests.

use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::Role;
use bizkit_testkit::{SeededUser, SignedIn, TestApp};

pub(crate) struct Fixture {
    pub(crate) app: TestApp,
    pub(crate) workspace: WorkspaceId,
    pub(crate) project: ProjectId,
    pub(crate) admin: SignedIn,
    pub(crate) member: SignedIn,
    pub(crate) outsider: SignedIn,
    pub(crate) admin_user: SeededUser,
    pub(crate) member_user: SeededUser,
}

pub(crate) async fn fixture() -> Fixture {
    let app = TestApp::new().await;
    let admin_user = app.seed_user("admin@example.com").await;
    let member_user = app.seed_user("member@example.com").await;
    let outsider_user = app.seed_user("outsider@example.com").await;
    let workspace = app
        .seed_workspace("acme", &[(admin_user.id, Role::Admin), (member_user.id, Role::Member)])
        .await;
    let project = app.seed_project(workspace, "site").await;
    let admin = app.seed_session(admin_user.id).await;
    let member = app.seed_session(member_user.id).await;
    let outsider = app.seed_session(outsider_user.id).await;
    Fixture { app, workspace, project, admin, member, outsider, admin_user, member_user }
}

impl Fixture {
    pub(crate) fn ws(&self, tail: &str) -> String {
        format!("/api/v1/workspaces/{}{tail}", self.workspace)
    }
}
