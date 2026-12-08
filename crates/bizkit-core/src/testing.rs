//! Fixtures shared by the unit tests: a `widgets` module with a list and a
//! create operation and public routes, an app built around it, and callers
//! picked by an `x-test-principal` header.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use axum_test::TestServer;
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::config::Config;
use crate::error::ApiError;
use crate::ids::{ProjectId, SessionId, TokenId, UserId, WorkspaceId};
use crate::module::{Module, ModuleContext, PublicOwner, PublicResolver, PublicTarget};
use crate::ops::{
    Access, AccessLookup, FakeAccess, Level, Method, OpCtx, Operation, Principal, Role, TokenLevel,
    TokenPrincipal, UserPrincipal,
};
use crate::time::FakeClock;
use crate::validate::Validate;
use crate::{App, AppOptions, Platform};

/// Options with a fresh secrets key, since building an app needs one.
pub(crate) fn options() -> AppOptions {
    AppOptions { secrets_key: Some(crate::secrets::SecretKey::generate()), ..AppOptions::default() }
}

/// The input of `widgets.list`.
#[derive(Debug, Deserialize, ToSchema)]
#[expect(dead_code, reason = "path params; the scope carries what the operation uses")]
#[serde(deny_unknown_fields)]
pub(crate) struct ListWidgets {
    workspace_id: WorkspaceId,
    project_id: ProjectId,
    /// Seconds to wait for a new widget.
    wait: Option<u32>,
}

impl Validate for ListWidgets {}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct WidgetList {
    workspace_id: WorkspaceId,
    project_id: ProjectId,
    wait: Option<u32>,
    items: Vec<String>,
}

pub(crate) struct WidgetsList;

impl Operation for WidgetsList {
    type Input = ListWidgets;
    type Output = WidgetList;
    const ID: &'static str = "widgets.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/widgets";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "List widgets";

    fn call(
        &self,
        cx: OpCtx,
        input: ListWidgets,
    ) -> impl Future<Output = Result<WidgetList, ApiError>> + Send {
        std::future::ready(cx.project_scope().map(|scope| WidgetList {
            workspace_id: scope.workspace_id(),
            project_id: scope.project_id(),
            wait: input.wait,
            items: Vec::new(),
        }))
    }
}

/// The input of `widgets.create`.
#[derive(Debug, Deserialize, ToSchema)]
#[expect(dead_code, reason = "path params; the scope carries what the operation uses")]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateWidget {
    workspace_id: WorkspaceId,
    project_id: ProjectId,
    name: String,
}

impl Validate for CreateWidget {
    fn validate(&self) -> Result<(), crate::validate::FieldErrors> {
        let mut errors = crate::validate::FieldErrors::default();
        crate::validate::check_name(&mut errors, "name", &self.name);
        errors.into_result()
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct Widget {
    name: String,
    caller: Option<String>,
}

pub(crate) struct WidgetsCreate;

impl Operation for WidgetsCreate {
    type Input = CreateWidget;
    type Output = Widget;
    const ID: &'static str = "widgets.create";
    const METHOD: Method = Method::Post;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/widgets";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Create a widget";
    const SUCCESS: crate::ops::Success = crate::ops::Success::Created;

    fn call(
        &self,
        cx: OpCtx,
        input: CreateWidget,
    ) -> impl Future<Output = Result<Widget, ApiError>> + Send {
        std::future::ready(Ok(Widget { name: input.name, caller: cx.principal_key() }))
    }
}

/// What the fixture's public resolver finds for the key `wk_good`.
#[derive(Debug)]
pub(crate) struct Keys {
    pub(crate) workspace: WorkspaceId,
    pub(crate) project: ProjectId,
}

struct WidgetResolver(Arc<Keys>);

impl PublicResolver for WidgetResolver {
    fn resolve<'a>(
        &'a self,
        _platform: &'a Platform,
        key: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<Option<PublicTarget>>> {
        let target = match key {
            "wk_good" => Some(PublicTarget {
                workspace_id: self.0.workspace,
                project_id: self.0.project,
                entity_id: "widget-1".to_owned(),
            }),
            "wk_error" => return Box::pin(async { anyhow::bail!("lookup failed") }),
            _ => None,
        };
        Box::pin(async move { Ok(target) })
    }
}

#[derive(Debug, Serialize)]
struct Hello {
    entity_id: String,
    scope: String,
}

async fn hello(Extension(owner): Extension<PublicOwner>) -> axum::Json<Hello> {
    axum::Json(Hello {
        entity_id: owner.entity_id,
        scope: format!("{}/{}", owner.scope.workspace_id(), owner.scope.project_id()),
    })
}

/// The test module.
#[derive(Debug)]
pub(crate) struct Widgets {
    pub(crate) keys: Arc<Keys>,
}

impl Module for Widgets {
    fn name(&self) -> &'static str {
        "widgets"
    }

    fn describe(&self) -> &'static str {
        "Widgets for tests"
    }

    fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
        cx.op(WidgetsList)?;
        cx.op(WidgetsCreate)?;
        cx.tenant_tables(&["widgets"])?;
        let router = Router::new().route("/{key}/hello", get(hello));
        cx.public_routes(
            "/w",
            router,
            WidgetResolver(Arc::clone(&self.keys)),
            utoipa::openapi::OpenApi::new(
                utoipa::openapi::InfoBuilder::new().title("widgets").version("0").build(),
                utoipa::openapi::Paths::new(),
            ),
        )
    }
}

/// An app around [`Widgets`] with a fake access lookup and clock.
pub(crate) struct World {
    pub(crate) server: TestServer,
    pub(crate) access: Arc<FakeAccess>,
    pub(crate) workspace: WorkspaceId,
    pub(crate) project: ProjectId,
    _dir: tempfile::TempDir,
}

impl World {
    pub(crate) async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let workspace = WorkspaceId::new();
        let project = ProjectId::new();
        let access = Arc::new(FakeAccess::default());
        access.add_project(workspace, project);
        access.add_member(workspace, ADMIN_USER, Role::Admin);
        access.add_member(workspace, MEMBER_USER, Role::Member);
        let config = Config { data_dir: dir.path().to_path_buf(), ..Config::default() };
        let module = Widgets { keys: Arc::new(Keys { workspace, project }) };
        let shared_access: Arc<dyn AccessLookup> = Arc::<FakeAccess>::clone(&access);
        let options = AppOptions {
            clock: Arc::new(FakeClock::new(crate::time::UnixMillis(1_700_000_000_000))),
            access: Some(shared_access),
            ..options()
        };
        let app = App::build(config, vec![Box::new(module)], options).await.unwrap();
        let router = app.router.layer(middleware::from_fn_with_state(workspace, inject_principal));
        Self { server: TestServer::new(router), access, workspace, project, _dir: dir }
    }

    pub(crate) fn widgets_path(&self) -> String {
        format!("/api/v1/workspaces/{}/projects/{}/widgets", self.workspace, self.project)
    }
}

const ADMIN_USER: UserId = UserId(uuid_of(1));
const MEMBER_USER: UserId = UserId(uuid_of(2));

const fn uuid_of(n: u128) -> uuid::Uuid {
    uuid::Uuid::from_u128(0x0190_a5d0_0000_7000_8000_0000_0000_0000 + n)
}

/// The callers a test can name in `x-test-principal`.
pub(crate) const CALLERS: [&str; 6] = ["admin", "member", "stranger", "read", "write", "other"];

/// The `read` and `write` tokens belong to `workspace`; the `other` token
/// belongs to a workspace that doesn't exist.
fn principal_named(name: &str, workspace: WorkspaceId) -> Option<Principal> {
    let token = |level, workspace_id| {
        Some(Principal::Token(TokenPrincipal {
            token_id: TokenId(uuid_of(10)),
            workspace_id,
            level,
        }))
    };
    match name {
        "admin" => Some(user(ADMIN_USER, "admin")),
        "member" => Some(user(MEMBER_USER, "member")),
        "stranger" => Some(user(UserId(uuid_of(3)), "stranger")),
        "read" => token(TokenLevel::Read, workspace),
        "write" => token(TokenLevel::Write, workspace),
        "other" => token(TokenLevel::Write, WorkspaceId::new()),
        _ => None,
    }
}

fn user(user_id: UserId, name: &str) -> Principal {
    Principal::User(UserPrincipal {
        user_id,
        email: format!("{name}@example.com"),
        session_id: SessionId(uuid_of(20)),
    })
}

async fn inject_principal(
    State(workspace): State<WorkspaceId>,
    mut request: Request,
    next: Next,
) -> Response {
    let name = request
        .headers()
        .get("x-test-principal")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    if let Some(principal) = name.and_then(|name| principal_named(&name, workspace)) {
        request.extensions_mut().insert(principal);
    }
    next.run(request).await
}
