//! The MCP adapter: every workspace and project operation as a tool, over
//! stateless Streamable HTTP, for API tokens only.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::{IntoResponse as _, Response};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{Map, Value};
use tokio_util::sync::CancellationToken;

use super::authorize::{RawIds, feature_enabled};
use super::registry::{RegisteredOp, Registry};
use super::{Access, Level, Method, Principal, TokenPrincipal};
use crate::app::Platform;
use crate::error::ApiError;
use crate::validate::FieldErrors;

/// The longest `wait` (seconds) an MCP call may ask for. Operations with a
/// `wait` input long-poll, and an agent's client gives up on a call long
/// before an HTTP client would. A larger value is lowered, not refused.
pub(crate) const MAX_WAIT: u32 = 10;

/// A tool and the operation behind it.
#[derive(Debug, Clone)]
pub(crate) struct McpTool {
    pub(crate) op_id: &'static str,
    pub(crate) tool: Tool,
}

/// The tools for every workspace and project operation, keyed by tool name.
pub(crate) fn tools(registry: &Registry) -> BTreeMap<String, McpTool> {
    registry
        .registered()
        .filter_map(|op| {
            let level = op.meta.access.level()?;
            let name = tool_name(op.meta.id);
            let schema = input_schema(&op.input_schema, registry.components());
            let mut tool = Tool::new(name.clone(), op.meta.summary, Arc::new(schema));
            // A read-level POST (a query with a JSON body) changes nothing either.
            let read_only = op.meta.method == Method::Get || level == Level::Read;
            tool.annotations = Some(
                ToolAnnotations::new()
                    .read_only(read_only)
                    .destructive(op.meta.method == Method::Delete),
            );
            Some((name, McpTool { op_id: op.meta.id, tool }))
        })
        .collect()
}

/// `projects.list` → `projects_list`.
pub(crate) fn tool_name(op_id: &str) -> String {
    op_id.replace('.', "_")
}

/// The tool schema: the input schema without `workspace_id` (the token fills
/// it; `project_id` stays, so the agent picks the project), with component refs rewritten to `#/$defs/...` and the components
/// they reach inlined under `$defs`.
pub(crate) fn input_schema(
    input: &Map<String, Value>,
    components: &BTreeMap<String, Value>,
) -> Map<String, Value> {
    let mut schema = input.clone();
    if let Some(Value::Object(props)) = schema.get_mut("properties") {
        props.remove("workspace_id");
    }
    if let Some(Value::Array(required)) = schema.get_mut("required") {
        required.retain(|name| name != "workspace_id");
        if required.is_empty() {
            schema.remove("required");
        }
    }
    schema.insert("type".to_owned(), Value::from("object"));

    let mut defs = BTreeMap::new();
    let mut pending: Vec<String> = Vec::new();
    collect_refs(&Value::Object(schema.clone()), &mut pending);
    while let Some(name) = pending.pop() {
        if defs.contains_key(&name) {
            continue;
        }
        if let Some(component) = components.get(&name) {
            collect_refs(component, &mut pending);
            defs.insert(name, rewrite_refs(component.clone()));
        }
    }
    let Value::Object(mut schema) = rewrite_refs(Value::Object(schema)) else { return Map::new() };
    if !defs.is_empty() {
        schema.insert("$defs".to_owned(), Value::Object(defs.into_iter().collect()));
    }
    schema
}

const COMPONENT_PREFIX: &str = "#/components/schemas/";

fn collect_refs(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let Some(name) = map
                .get("$ref")
                .and_then(Value::as_str)
                .and_then(|r| r.strip_prefix(COMPONENT_PREFIX))
            {
                out.push(name.to_owned());
            }
            map.values().for_each(|v| collect_refs(v, out));
        }
        Value::Array(items) => items.iter().for_each(|v| collect_refs(v, out)),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}

fn rewrite_refs(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, v)| match (key.as_str(), v) {
                    ("$ref", Value::String(target)) => {
                        let rewritten = target
                            .strip_prefix(COMPONENT_PREFIX)
                            .map_or_else(|| target.clone(), |name| format!("#/$defs/{name}"));
                        (key, Value::String(rewritten))
                    }
                    (_, v) => (key, rewrite_refs(v)),
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(rewrite_refs).collect()),
        scalar @ (Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_)) => scalar,
    }
}

/// The rmcp handler.
#[derive(Debug, Clone)]
pub(crate) struct McpHandler {
    registry: Arc<Registry>,
    tools: Arc<BTreeMap<String, McpTool>>,
    platform: Platform,
}

impl McpHandler {
    fn token(ctx: &RequestContext<RoleServer>) -> Result<(TokenPrincipal, String), ErrorData> {
        let parts = ctx.extensions.get::<http::request::Parts>();
        let request_id =
            parts.map_or_else(|| "-".to_owned(), |parts| super::http::request_id(&parts.headers));
        match parts.and_then(|parts| parts.extensions.get::<Principal>()) {
            Some(Principal::Token(token)) => Ok((token.clone(), request_id)),
            _ => Err(ErrorData::invalid_request("an API token is required", None)),
        }
    }

    /// The tools the token's level allows, without those of modules turned
    /// off in its workspace.
    async fn list_tools_now(
        &self,
        ctx: &RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let (token, _) = Self::token(ctx)?;
        let mut modules = BTreeSet::new();
        for tool in self.tools.values() {
            if let Some(op) = self.registry.get(tool.op_id) {
                modules.insert(op.owner);
            }
        }
        let mut off = BTreeSet::new();
        for owner in modules {
            if let super::authorize::Owner::Module(module) = owner {
                let on = feature_enabled(self.platform.access(), token.workspace_id, module)
                    .await
                    .map_err(|err| ErrorData::internal_error(err.to_string(), None))?;
                if !on {
                    off.insert(module);
                }
            }
        }
        let tools = self
            .tools
            .values()
            .filter(|tool| {
                self.registry.get(tool.op_id).is_some_and(|op| {
                    let allowed = op.meta.access.level().is_some_and(|l| token.level.grants(l));
                    let enabled = match op.owner {
                        super::authorize::Owner::Core => true,
                        super::authorize::Owner::Module(module) => !off.contains(module),
                    };
                    allowed && enabled
                })
            })
            .map(|tool| tool.tool.clone())
            .collect();
        Ok(ListToolsResult::with_all_items(tools))
    }

    async fn call(
        &self,
        token: TokenPrincipal,
        request_id: String,
        request: CallToolRequestParams,
    ) -> Result<Value, ApiError> {
        let tool = self.tools.get(request.name.as_ref()).ok_or(ApiError::NotFound)?;
        let op = self.registry.get(tool.op_id).ok_or(ApiError::NotFound)?;
        let workspace_id = token.workspace_id.to_string();
        let mut input = request.arguments.unwrap_or_default();
        input.insert("workspace_id".to_owned(), Value::String(workspace_id.clone()));
        let project_id = project_id_of(op, &input)?;
        cap_wait(op, &mut input);
        let ids = RawIds { workspace_id: Some(&workspace_id), project_id: project_id.as_deref() };
        let principal = Some(Principal::Token(token));
        let cx = Registry::authorize(op, &self.platform, principal, ids, request_id).await?;
        Registry::invoke(op, cx, Value::Object(input)).await
    }
}

/// The `project_id` argument of a project operation. Without a path to
/// carry it, a missing one is an input error rather than a 404.
fn project_id_of(
    op: &RegisteredOp,
    input: &Map<String, Value>,
) -> Result<Option<String>, ApiError> {
    if !matches!(op.meta.access, Access::Project(_)) {
        return Ok(None);
    }
    if let Some(Value::String(id)) = input.get("project_id") {
        return Ok(Some(id.clone()));
    }
    let mut errors = FieldErrors::default();
    errors.add("project_id", "is required");
    Err(errors.into())
}

/// Lowers a `wait` argument to [`MAX_WAIT`] for operations that have one.
fn cap_wait(op: &RegisteredOp, input: &mut Map<String, Value>) {
    if !op.field_kinds.contains_key("wait") {
        return;
    }
    let Some(wait) = input.get_mut("wait") else { return };
    if wait.as_f64().is_some_and(|seconds| seconds > f64::from(MAX_WAIT)) {
        *wait = Value::from(MAX_WAIT);
    }
}

/// Answers 401 unless the request carries a token principal, so sessions and
/// anonymous callers never reach the MCP service.
pub(crate) async fn require_token(request: Request, next: Next) -> Response {
    match request.extensions().get::<Principal>() {
        Some(Principal::Token(_)) => next.run(request).await,
        Some(Principal::User(_)) | None => ApiError::Unauthenticated.into_response(),
    }
}

impl ServerHandler for McpHandler {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("bizkit", env!("CARGO_PKG_VERSION")))
            .with_instructions("Tools act on the workspace the API token belongs to.")
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        self.list_tools_now(&ctx).await
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let (token, request_id) = Self::token(&ctx)?;
        if !self.tools.contains_key(request.name.as_ref()) {
            return Err(ErrorData::invalid_params(format!("unknown tool {}", request.name), None));
        }
        let result = match self.call(token, request_id.clone(), request).await {
            Ok(output) => CallToolResult::structured(output),
            Err(err) => {
                err.log(&request_id);
                let body = serde_json::to_value(err.body()).unwrap_or(Value::Null);
                let mut result = CallToolResult::error(vec![ContentBlock::text(body.to_string())]);
                result.structured_content = Some(body);
                result
            }
        };
        Ok(result.into())
    }
}

/// The Streamable HTTP service for `/mcp`.
pub(crate) fn service(
    registry: &Arc<Registry>,
    platform: &Platform,
    shutdown: CancellationToken,
) -> StreamableHttpService<McpHandler, LocalSessionManager> {
    let handler = McpHandler {
        registry: Arc::clone(registry),
        tools: Arc::new(tools(registry)),
        platform: platform.clone(),
    };
    // Host checks guard servers that trust ambient credentials against DNS
    // rebinding. /mcp accepts only bearer API tokens, which a browser never
    // attaches on its own, and bizkit runs behind arbitrary public hostnames.
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_sse_keep_alive(None)
        .disable_allowed_hosts()
        .with_cancellation_token(shutdown);
    StreamableHttpService::new(move || Ok(handler.clone()), Arc::default(), config)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn rewrites_refs_and_inlines_components() {
        let input = json!({
            "type": "object",
            "required": ["workspace_id", "item"],
            "properties": {
                "workspace_id": { "$ref": "#/components/schemas/WorkspaceId" },
                "item": { "$ref": "#/components/schemas/Item" },
            },
        });
        let components = BTreeMap::from([
            ("WorkspaceId".to_owned(), json!({ "type": "string", "format": "uuid" })),
            (
                "Item".to_owned(),
                json!({ "type": "object", "properties": { "tag": { "$ref": "#/components/schemas/Tag" } } }),
            ),
            ("Tag".to_owned(), json!({ "type": "string" })),
            ("Unused".to_owned(), json!({ "type": "string" })),
        ]);
        let schema = input_schema(input.as_object().unwrap(), &components);
        insta::assert_json_snapshot!(Value::Object(schema), @r##"
        {
          "$defs": {
            "Item": {
              "properties": {
                "tag": {
                  "$ref": "#/$defs/Tag"
                }
              },
              "type": "object"
            },
            "Tag": {
              "type": "string"
            }
          },
          "properties": {
            "item": {
              "$ref": "#/$defs/Item"
            }
          },
          "required": [
            "item"
          ],
          "type": "object"
        }
        "##);
    }
}

#[cfg(test)]
mod adapter_tests {
    use axum::http::{HeaderName, HeaderValue, StatusCode};
    use serde_json::json;

    use super::*;
    use crate::testing::World;

    async fn post(
        world: &World,
        caller: Option<&'static str>,
        message: &Value,
    ) -> (StatusCode, Value) {
        let mut request = world
            .server
            .post("/mcp")
            .add_header(
                HeaderName::from_static("accept"),
                HeaderValue::from_static("application/json, text/event-stream"),
            )
            .add_header(
                HeaderName::from_static("mcp-protocol-version"),
                HeaderValue::from_static("2025-06-18"),
            )
            .json(message);
        if let Some(caller) = caller {
            request = request.add_header(
                HeaderName::from_static("x-test-principal"),
                HeaderValue::from_static(caller),
            );
        }
        let response = request.await;
        let status = response.status_code();
        let text = response.text();
        let body = serde_json::from_str(&text).unwrap_or_else(|_| {
            text.lines()
                .filter_map(|line| line.strip_prefix("data:"))
                .find_map(|data| serde_json::from_str(data.trim()).ok())
                .unwrap_or(Value::Null)
        });
        (status, body)
    }

    async fn rpc(world: &World, caller: &'static str, method: &str, params: Value) -> Value {
        let message = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        let (status, body) = post(world, Some(caller), &message).await;
        assert_eq!(status, StatusCode::OK, "{method}: {body}");
        body
    }

    async fn tool_names(world: &World, caller: &'static str) -> Vec<String> {
        let body = rpc(world, caller, "tools/list", json!({})).await;
        body["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_owned())
            .collect()
    }

    async fn widget_tools(world: &World, caller: &'static str) -> Vec<String> {
        let mut names = tool_names(world, caller).await;
        names.retain(|name| name.starts_with("widgets_"));
        names
    }

    async fn call(world: &World, caller: &'static str, tool: &str, arguments: Value) -> Value {
        let params = json!({"name": tool, "arguments": arguments});
        rpc(world, caller, "tools/call", params).await["result"].clone()
    }

    #[tokio::test]
    async fn only_tokens_get_in() {
        let world = World::new().await;
        let message = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
        for caller in [None, Some("admin"), Some("member")] {
            let (status, body) = post(&world, caller, &message).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{caller:?}");
            assert_eq!(body["error"]["code"], "unauthenticated", "{caller:?}");
        }
    }

    #[tokio::test]
    async fn tools_list_follows_the_token_level() {
        let world = World::new().await;
        assert_eq!(widget_tools(&world, "write").await, ["widgets_create", "widgets_list"]);
        assert_eq!(widget_tools(&world, "read").await, ["widgets_list"]);
        let core_read = tool_names(&world, "read").await;
        assert!(
            core_read.contains(&"projects_list".to_owned()),
            "read tools of core: {core_read:?}"
        );
        assert!(!core_read.contains(&"projects_create".to_owned()), "a read token can't write");
        let core_write = tool_names(&world, "write").await;
        for admin_only in ["members_update", "invites_create", "workspaces_delete", "tokens_create"]
        {
            assert!(!core_write.contains(&admin_only.to_owned()), "{admin_only} is admin only");
        }
    }

    #[tokio::test]
    async fn tool_schemas_drop_workspace_id_and_keep_project_id() {
        let world = World::new().await;
        let body = rpc(&world, "write", "tools/list", json!({})).await;
        let tools = body["result"]["tools"].as_array().unwrap();
        let list = tools.iter().find(|tool| tool["name"] == "widgets_list").unwrap();
        let schema = &list["inputSchema"];
        let properties: Vec<&String> = schema["properties"].as_object().unwrap().keys().collect();
        assert_eq!(properties, ["project_id", "wait"], "workspace_id comes from the token");
        assert_eq!(schema["required"], json!(["project_id"]), "required");
        assert_eq!(list["description"], "List widgets", "summary");
        assert_eq!(list["annotations"]["readOnlyHint"], true, "read-only");
    }

    #[tokio::test]
    async fn a_module_turned_off_leaves_its_tools_out_and_refuses_calls() {
        let world = World::new().await;
        world.access.disable_feature(world.workspace, "widgets");
        assert!(widget_tools(&world, "write").await.is_empty(), "no widget tools while off");
        assert!(
            tool_names(&world, "write").await.contains(&"projects_list".to_owned()),
            "core's tools stay"
        );
        let result =
            call(&world, "write", "widgets_list", json!({"project_id": world.project.to_string()}))
                .await;
        assert_eq!(result["isError"], true, "refused");
        assert_eq!(
            result["structuredContent"]["error"]["message"],
            "the widgets feature is off in this workspace",
            "message"
        );
    }

    #[tokio::test]
    async fn a_call_round_trips_through_the_registry() {
        let world = World::new().await;
        let result = call(
            &world,
            "write",
            "widgets_create",
            json!({"project_id": world.project.to_string(), "name": "gizmo"}),
        )
        .await;
        assert_ne!(result["isError"], true, "{result}");
        assert_eq!(result["structuredContent"]["name"], "gizmo", "output");
        assert!(
            result["structuredContent"]["caller"].as_str().unwrap().starts_with("token:"),
            "the token is the principal"
        );

        let listed =
            call(&world, "read", "widgets_list", json!({"project_id": world.project.to_string()}))
                .await;
        assert_eq!(
            listed["structuredContent"]["workspace_id"],
            world.workspace.to_string(),
            "workspace_id filled from the token"
        );
    }

    #[tokio::test]
    async fn arguments_cannot_pick_another_workspace() {
        let world = World::new().await;
        let result = call(
            &world,
            "write",
            "widgets_list",
            json!({"project_id": world.project.to_string(), "workspace_id": crate::ids::WorkspaceId::new().to_string()}),
        )
        .await;
        assert_eq!(
            result["structuredContent"]["workspace_id"],
            world.workspace.to_string(),
            "the token's workspace wins"
        );
    }

    #[tokio::test]
    async fn calls_are_checked_like_http() {
        let world = World::new().await;
        let args = json!({"project_id": world.project.to_string(), "name": "gizmo"});
        let denied = call(&world, "read", "widgets_create", args).await;
        assert_eq!(denied["structuredContent"]["error"]["code"], "forbidden", "read token");

        let other_project = json!({"project_id": crate::ids::ProjectId::new().to_string()});
        let missing = call(&world, "write", "widgets_list", other_project).await;
        assert_eq!(missing["structuredContent"]["error"]["code"], "not_found", "foreign project");

        let no_project = call(&world, "write", "widgets_list", json!({})).await;
        assert_eq!(
            no_project["structuredContent"]["error"]["fields"]["project_id"][0], "is required",
            "missing project_id"
        );
    }

    #[tokio::test]
    async fn wait_is_capped_at_ten_seconds() {
        let world = World::new().await;
        let project_id = world.project.to_string();
        for (asked, got) in [(99, 10), (10, 10), (3, 3)] {
            let result = call(
                &world,
                "read",
                "widgets_list",
                json!({"project_id": project_id, "wait": asked}),
            )
            .await;
            assert_eq!(result["structuredContent"]["wait"], got, "asked {asked}");
        }
        let result = call(&world, "read", "widgets_list", json!({"project_id": project_id})).await;
        assert_eq!(result["structuredContent"]["wait"], Value::Null, "absent stays absent");
    }

    #[tokio::test]
    async fn unknown_tools_are_protocol_errors() {
        let world = World::new().await;
        let body =
            rpc(&world, "write", "tools/call", json!({"name": "nope", "arguments": {}})).await;
        assert!(body["error"]["message"].as_str().unwrap().contains("unknown tool"), "{body}");
    }
}
