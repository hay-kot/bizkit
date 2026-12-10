//! The app end to end over HTTP, with the `widgets` fixture module.

use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum_test::{TestRequest, TestResponse};
use serde_json::{Value, json};

use crate::testing::{CALLERS, Keys, Widgets, World};
use crate::{App, Config};

fn as_caller(request: TestRequest, caller: &'static str) -> TestRequest {
    request
        .add_header(HeaderName::from_static("x-test-principal"), HeaderValue::from_static(caller))
}

async fn list(world: &World, caller: Option<&'static str>) -> TestResponse {
    let request = world.server.get(&world.widgets_path());
    match caller {
        Some(caller) => as_caller(request, caller).await,
        None => request.await,
    }
}

async fn create(world: &World, caller: Option<&'static str>) -> TestResponse {
    let request = world.server.post(&world.widgets_path()).json(&json!({"name": "gizmo"}));
    match caller {
        Some(caller) => as_caller(request, caller).await,
        None => request.await,
    }
}

#[tokio::test]
async fn meta_is_public_and_lists_the_modules() {
    let world = World::new().await;
    let response = world.server.get("/api/v1/meta").await;
    response.assert_status_ok();
    response.assert_json(&json!({
        "version": crate::build_info::VERSION,
        "modules": ["widgets"],
        "sign_in": {"google": false, "email": false},
    }));
}

#[tokio::test]
async fn health_check_answers_ok_with_the_build() {
    let world = World::new().await;
    let response = world.server.get("/healthz").await;
    response.assert_status_ok();
    response.assert_json(&json!({
        "status": "ok",
        "version": crate::build_info::VERSION,
        "commit": crate::build_info::COMMIT,
        "date": crate::build_info::DATE,
    }));
}

#[tokio::test]
async fn responses_carry_a_request_id() {
    let world = World::new().await;
    let response = world.server.get("/healthz").await;
    assert!(response.maybe_header("x-request-id").is_some(), "x-request-id");
}

#[tokio::test]
async fn read_operations_by_caller() {
    let world = World::new().await;
    let mut statuses = Vec::new();
    for caller in CALLERS {
        statuses
            .push(format!("{caller}={}", list(&world, Some(caller)).await.status_code().as_u16()));
    }
    statuses.push(format!("anonymous={}", list(&world, None).await.status_code().as_u16()));
    insta::assert_snapshot!(statuses.join(" "), @"admin=200 member=200 stranger=404 read=200 write=200 other=404 anonymous=401");
}

#[tokio::test]
async fn write_operations_by_caller() {
    let world = World::new().await;
    let mut statuses = Vec::new();
    for caller in CALLERS {
        statuses.push(format!(
            "{caller}={}",
            create(&world, Some(caller)).await.status_code().as_u16()
        ));
    }
    statuses.push(format!("anonymous={}", create(&world, None).await.status_code().as_u16()));
    insta::assert_snapshot!(statuses.join(" "), @"admin=201 member=201 stranger=404 read=403 write=201 other=404 anonymous=401");
}

#[tokio::test]
async fn operations_see_the_checked_scope_and_the_caller() {
    let world = World::new().await;
    let listed = list(&world, Some("member")).await.json::<Value>();
    assert_eq!(listed["workspace_id"], world.workspace.to_string(), "workspace from the scope");
    assert_eq!(listed["project_id"], world.project.to_string(), "project from the scope");

    let by_token = create(&world, Some("write")).await.json::<Value>();
    assert!(by_token["caller"].as_str().unwrap().starts_with("token:"), "principal key");
    let by_user = create(&world, Some("admin")).await.json::<Value>();
    assert!(by_user["caller"].as_str().unwrap().starts_with("user:"), "principal key");
}

#[tokio::test]
async fn query_params_reach_the_input() {
    let world = World::new().await;
    let response =
        as_caller(world.server.get(&world.widgets_path()).add_query_param("wait", 3), "admin")
            .await;
    assert_eq!(response.json::<Value>()["wait"], 3, "wait coerced to a number");
}

#[tokio::test]
async fn a_project_outside_the_workspace_is_404() {
    let world = World::new().await;
    let path = format!(
        "/api/v1/workspaces/{}/projects/{}/widgets",
        world.workspace,
        crate::ids::ProjectId::new()
    );
    let response = as_caller(world.server.get(&path), "admin").await;
    response.assert_status(StatusCode::NOT_FOUND);
    response.assert_json(&json!({"error": {"code": "not_found", "message": "not found"}}));

    let unparsable =
        as_caller(world.server.get("/api/v1/workspaces/nope/projects/nope/widgets"), "admin").await;
    unparsable.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_module_turned_off_answers_403_and_core_keeps_working() {
    let world = World::new().await;
    world.access.disable_feature(world.workspace, "widgets");
    let response = list(&world, Some("admin")).await;
    response.assert_status(StatusCode::FORBIDDEN);
    response.assert_json(&json!({"error": {
        "code": "forbidden",
        "message": "the widgets feature is off in this workspace",
    }}));
    world.server.get("/api/v1/meta").await.assert_status_ok();

    world.access.enable_feature(world.workspace, "widgets");
    list(&world, Some("admin")).await.assert_status_ok();
}

#[tokio::test]
async fn invalid_input_is_422_with_field_errors() {
    let world = World::new().await;
    let response =
        as_caller(world.server.post(&world.widgets_path()).json(&json!({"name": "  "})), "admin")
            .await;
    response.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        response.json::<Value>()["error"]["fields"]["name"][0],
        "must not be empty",
        "field"
    );

    let unknown_field = as_caller(
        world.server.post(&world.widgets_path()).json(&json!({"name": "x", "extra": 1})),
        "admin",
    )
    .await;
    unknown_field.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn unknown_api_paths_answer_json_404() {
    let world = World::new().await;
    let response = world.server.get("/api/v1/nothing").await;
    response.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(response.json::<Value>()["error"]["code"], "not_found", "error body");
}

#[tokio::test]
async fn oversized_bodies_are_refused() {
    let world = World::new().await;
    let big = "x".repeat(1024 * 1024 + 1);
    let response =
        as_caller(world.server.post(&world.widgets_path()).json(&json!({"name": big})), "admin")
            .await;
    let status = response.status_code();
    assert!(
        status == StatusCode::PAYLOAD_TOO_LARGE || status == StatusCode::BAD_REQUEST,
        "the limit layer says 413 and the adapter's own read says 400, got {status}"
    );
}

#[tokio::test]
async fn config_sections_for_missing_modules_fail_the_build() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = Config { data_dir: dir.path().to_path_buf(), ..Config::default() };
    config.modules.insert("forms".to_owned(), json!({}));
    let err = App::build(config, Vec::new(), crate::testing::options()).await.unwrap_err();
    insta::assert_snapshot!(err.to_string(), @"config modules.forms names no compiled-in module (have: none)");
}

#[tokio::test]
async fn module_names_must_be_unique_and_not_core() {
    let dir = tempfile::tempdir().unwrap();
    let keys = || {
        std::sync::Arc::new(Keys {
            workspace: crate::ids::WorkspaceId::new(),
            project: crate::ids::ProjectId::new(),
        })
    };
    let config = Config { data_dir: dir.path().to_path_buf(), ..Config::default() };
    let modules: Vec<Box<dyn crate::Module>> =
        vec![Box::new(Widgets { keys: keys() }), Box::new(Widgets { keys: keys() })];
    let err = App::build(config, modules, crate::testing::options()).await.unwrap_err();
    insta::assert_snapshot!(err.to_string(), @"module widgets is listed twice or named like core");
}

#[tokio::test]
async fn build_creates_the_database_in_the_data_dir() {
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path().join("nested").join("data");
    let config = Config { data_dir: data_dir.clone(), ..Config::default() };
    let app = App::build(config, Vec::new(), crate::testing::options()).await.unwrap();
    assert!(data_dir.join("bizkit.db").is_file(), "database file");
    let migrations: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations")
        .fetch_one(app.platform.db().read())
        .await
        .unwrap();
    assert_eq!(migrations, 4, "core's four migrations ran");
}
