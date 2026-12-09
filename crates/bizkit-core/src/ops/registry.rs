//! The operation registry: registration checks, type erasure and the access
//! check that HTTP and MCP share.

use std::any::TypeId;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::pin::Pin;
use std::sync::Arc;

use anyhow::{Context as _, bail};
use axum::http::StatusCode;
use serde_json::Value;

use super::alias::RegisteredAlias;
use super::authorize::{Owner, RawIds, authorize};
use super::{Access, Method, NoContent, NoInput, OpCtx, Operation, Principal, Success};
use crate::app::Platform;
use crate::error::ApiError;
use crate::validate::{Validate as _, from_json};

/// What the registry knows about an operation, for docs and tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpMeta {
    /// The operation ID.
    pub id: &'static str,
    /// The name of the module that registered it, `core` for core's own.
    pub module: &'static str,
    /// The HTTP method.
    pub method: Method,
    /// The path under `/api/v1`.
    pub path: &'static str,
    /// Who may call it.
    pub access: Access,
    /// The success status.
    pub success: Success,
    /// The one-line summary.
    pub summary: &'static str,
    /// OpenAPI tags.
    pub tags: &'static [&'static str],
    /// The `{...}` names in the path, in order.
    pub path_params: Vec<&'static str>,
    /// Extra documented error statuses.
    pub errors: &'static [StatusCode],
    /// True when the input is [`NoInput`].
    pub no_input: bool,
}

/// How a path or query string value coerces into JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FieldKind {
    String,
    Integer,
    Number,
    Boolean,
    Array(Box<Self>),
}

type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

trait ErasedOp: Send + Sync + fmt::Debug {
    fn call_json(&self, cx: OpCtx, input: Value) -> BoxFuture<Result<Value, ApiError>>;
}

struct Erased<O>(Arc<O>);

impl<O: Operation> fmt::Debug for Erased<O> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Erased").field(&O::ID).finish()
    }
}

impl<O: Operation> ErasedOp for Erased<O> {
    fn call_json(&self, cx: OpCtx, input: Value) -> BoxFuture<Result<Value, ApiError>> {
        let op = Arc::clone(&self.0);
        Box::pin(async move {
            let input: O::Input = from_json(input)?;
            input.validate()?;
            let output = op.call(cx, input).await?;
            serde_json::to_value(output)
                .context("serializing the output")
                .map_err(ApiError::Internal)
        })
    }
}

/// A registered operation.
#[derive(Debug)]
pub(crate) struct RegisteredOp {
    pub(crate) meta: OpMeta,
    pub(crate) owner: Owner,
    /// The `Input` object schema, with refs into the registry's components.
    pub(crate) input_schema: serde_json::Map<String, Value>,
    /// How each top-level input field coerces from a string.
    pub(crate) field_kinds: BTreeMap<String, FieldKind>,
    /// The output component name; `None` for [`NoContent`].
    pub(crate) output: Option<String>,
    handler: Arc<dyn ErasedOp>,
}

/// Every operation, plus the schema components they use.
#[derive(Debug, Default)]
pub struct Registry {
    ops: BTreeMap<&'static str, RegisteredOp>,
    aliases: Vec<RegisteredAlias>,
    components: BTreeMap<String, Value>,
}

impl Registry {
    /// Adds `op` for `owner`, rejecting anything the router, spec or access
    /// check can't handle.
    ///
    /// # Errors
    ///
    /// When the ID or method and path are taken, a path param conflicts with
    /// another route's, a workspace or project path lacks its ID params, a
    /// path param isn't an input field, a module's operation sits outside
    /// `/workspaces/{workspace_id}/projects/{project_id}/<module>` or isn't
    /// project or public access, `NoContent` is mismatched, or a schema
    /// component name is taken by a different shape.
    pub(crate) fn add<O: Operation>(&mut self, owner: Owner, op: O) -> anyhow::Result<()> {
        self.check::<O>(owner).with_context(|| format!("registering operation {}", O::ID))?;
        let mut components = Vec::new();
        <O::Input as utoipa::ToSchema>::schemas(&mut components);
        <O::Output as utoipa::ToSchema>::schemas(&mut components);
        let is_no_content = TypeId::of::<O::Output>() == TypeId::of::<NoContent>();
        let output = if is_no_content {
            None
        } else {
            let name = <O::Output as utoipa::ToSchema>::name().into_owned();
            components.push((name.clone(), <O::Output as utoipa::PartialSchema>::schema()));
            Some(name)
        };
        let mut new_components = BTreeMap::new();
        for (name, schema) in components {
            let schema = serde_json::to_value(schema).context("serializing a schema")?;
            self.check_component(&name, &schema)
                .with_context(|| format!("registering operation {}", O::ID))?;
            new_components.insert(name, schema);
        }
        let Value::Object(input_schema) =
            serde_json::to_value(<O::Input as utoipa::PartialSchema>::schema())?
        else {
            bail!("operation {}: input schema must be an object", O::ID);
        };
        let field_kinds = field_kinds(&input_schema, |name| {
            new_components.get(name).or_else(|| self.components.get(name))
        });
        let path_params = path_params(O::PATH);
        let properties = input_schema.get("properties").and_then(Value::as_object);
        for param in &path_params {
            if !properties.is_some_and(|props| props.contains_key(*param)) {
                bail!("operation {}: path param {{{param}}} is not a field of the input", O::ID);
            }
        }
        self.components.extend(new_components);
        let meta = OpMeta {
            id: O::ID,
            module: owner.name(),
            method: O::METHOD,
            path: O::PATH,
            access: O::ACCESS,
            success: O::SUCCESS,
            summary: O::SUMMARY,
            tags: O::TAGS,
            path_params,
            errors: O::ERRORS,
            no_input: TypeId::of::<O::Input>() == TypeId::of::<NoInput>(),
        };
        let handler: Arc<dyn ErasedOp> = Arc::new(Erased(Arc::new(op)));
        self.ops.insert(
            O::ID,
            RegisteredOp { meta, owner, input_schema, field_kinds, output, handler },
        );
        Ok(())
    }

    /// Gives operation `op_id` a second route at `path`, keyed by one entity
    /// ID. A request resolves the workspace and project from the entity
    /// through `resolver`, then goes through the operation's own access
    /// check, so an alias grants nothing the operation doesn't.
    ///
    /// # Errors
    ///
    /// When the operation is unknown, belongs to another owner or isn't a
    /// project operation; when its path has params besides the workspace,
    /// project and one entity; when `path` isn't `/<module>/{entity}...` with
    /// that one param, or clashes with another route.
    pub(crate) fn add_alias(
        &mut self,
        owner: Owner,
        op_id: &'static str,
        path: &'static str,
        resolver: Arc<dyn crate::module::PublicResolver>,
    ) -> anyhow::Result<()> {
        self.check_alias(owner, op_id, path).with_context(|| format!("aliasing {op_id}"))?;
        let op = self.ops.get(op_id).context("operation vanished")?;
        let param = path_params(path).first().copied().context("alias without a param")?;
        self.aliases.push(RegisteredAlias { op_id, method: op.meta.method, path, param, resolver });
        Ok(())
    }

    fn check_alias(&self, owner: Owner, op_id: &str, path: &'static str) -> anyhow::Result<()> {
        let Some(op) = self.ops.get(op_id) else { bail!("no such operation") };
        if op.owner != owner {
            bail!("the operation belongs to {}", op.owner.name());
        }
        if !matches!(op.meta.access, Access::Project(_)) {
            bail!("only project operations have aliases");
        }
        let entity: Vec<&str> = op
            .meta
            .path_params
            .iter()
            .copied()
            .filter(|param| !matches!(*param, "workspace_id" | "project_id"))
            .collect();
        let [entity] = entity.as_slice() else {
            bail!("the operation needs exactly one entity param");
        };
        if path_params(path) != [*entity] {
            bail!("the alias path must have exactly the param {{{entity}}}");
        }
        let prefix = format!("/{}/", owner.name());
        if !path.starts_with(&prefix) {
            bail!("the alias path must start with {prefix}");
        }
        for existing in self.ops.values() {
            if existing.meta.method == op.meta.method && existing.meta.path == path {
                bail!("{path} is already operation {}", existing.meta.id);
            }
            if param_conflict(path, existing.meta.path).is_some() {
                bail!("{path} clashes with the param names of {}", existing.meta.path);
            }
        }
        if self.aliases.iter().any(|alias| alias.method == op.meta.method && alias.path == path) {
            bail!("{path} is already an alias");
        }
        Ok(())
    }

    /// Every alias, in registration order.
    pub(crate) fn aliases(&self) -> &[RegisteredAlias] {
        &self.aliases
    }

    fn check<O: Operation>(&self, owner: Owner) -> anyhow::Result<()> {
        if self.ops.contains_key(O::ID) {
            bail!("duplicate operation ID");
        }
        if !O::PATH.starts_with('/') {
            bail!("path {} must start with /", O::PATH);
        }
        for existing in self.ops.values() {
            if existing.meta.method == O::METHOD && existing.meta.path == O::PATH {
                bail!(
                    "{} {} is already operation {}",
                    O::METHOD.as_lower(),
                    O::PATH,
                    existing.meta.id
                );
            }
            if let Some((ours, theirs)) = param_conflict(O::PATH, existing.meta.path) {
                bail!(
                    "path {} names a param {{{ours}}} where {} (operation {}) names {{{theirs}}}",
                    O::PATH,
                    existing.meta.path,
                    existing.meta.id
                );
            }
        }
        check_access_path(O::ACCESS, O::PATH, owner)?;
        let no_content_output = TypeId::of::<O::Output>() == TypeId::of::<NoContent>();
        if (O::SUCCESS == Success::NoContent) != no_content_output {
            bail!("Success::NoContent and the NoContent output go together");
        }
        Ok(())
    }

    fn check_component(&self, name: &str, schema: &Value) -> anyhow::Result<()> {
        match self.components.get(name) {
            Some(existing) if existing != schema => {
                bail!("schema component {name} is already registered with a different shape")
            }
            _ => Ok(()),
        }
    }

    /// Every operation, sorted by ID.
    pub fn ops(&self) -> impl Iterator<Item = &OpMeta> {
        self.ops.values().map(|op| &op.meta)
    }

    pub(crate) fn registered(&self) -> impl Iterator<Item = &RegisteredOp> {
        self.ops.values()
    }

    pub(crate) fn get(&self, id: &str) -> Option<&RegisteredOp> {
        self.ops.get(id)
    }

    pub(crate) const fn components(&self) -> &BTreeMap<String, Value> {
        &self.components
    }

    /// The access check: see [`authorize`]. `ids` are the raw `{workspace_id}`
    /// and `{project_id}` values the request named.
    pub(crate) async fn authorize(
        op: &RegisteredOp,
        platform: &Platform,
        principal: Option<Principal>,
        ids: RawIds<'_>,
        request_id: String,
    ) -> Result<OpCtx, ApiError> {
        let scopes =
            authorize(platform.access(), op.meta.access, op.owner, principal.as_ref(), ids).await?;
        Ok(OpCtx::new(platform.clone(), principal, scopes.workspace, scopes.project, request_id))
    }

    /// Deserializes, validates and calls.
    pub(crate) async fn invoke(
        op: &RegisteredOp,
        cx: OpCtx,
        input: Value,
    ) -> Result<Value, ApiError> {
        op.handler.call_json(cx, input).await
    }
}

/// The rules that tie an operation's access to its path.
fn check_access_path(access: Access, path: &str, owner: Owner) -> anyhow::Result<()> {
    let params = path_params(path);
    match access {
        Access::Workspace(_) if !params.contains(&"workspace_id") => {
            bail!("workspace operations need {{workspace_id}} in the path");
        }
        Access::Project(_)
            if !(params.contains(&"workspace_id") && params.contains(&"project_id")) =>
        {
            bail!("project operations need {{workspace_id}} and {{project_id}} in the path");
        }
        Access::Public | Access::User | Access::Workspace(_) | Access::Project(_) => {}
    }
    let Owner::Module(module) = owner else { return Ok(()) };
    if !matches!(access, Access::Project(_) | Access::Public) {
        bail!("module {module} operations use project or public access, not {access}");
    }
    let prefix = format!("/workspaces/{{workspace_id}}/projects/{{project_id}}/{module}");
    if path != prefix && !path.starts_with(&format!("{prefix}/")) {
        bail!("module {module} paths must be {prefix} or below it");
    }
    Ok(())
}

/// The `{...}` names in `path`, in order.
pub(crate) fn path_params(path: &str) -> Vec<&str> {
    path.split('/').filter_map(|seg| seg.strip_prefix('{')?.strip_suffix('}')).collect()
}

/// Axum panics when two routes name a param differently at the same position
/// under the same prefix (`/w/{workspace_id}/x` beside `/w/{id}/y`). Returns
/// the two names when `a` and `b` would.
fn param_conflict(a: &'static str, b: &'static str) -> Option<(&'static str, &'static str)> {
    let param = |seg: &'static str| seg.strip_prefix('{').and_then(|s| s.strip_suffix('}'));
    for (x, y) in a.split('/').zip(b.split('/')) {
        match (param(x), param(y)) {
            (Some(p), Some(q)) if p != q => return Some((p, q)),
            (Some(_), Some(_)) => {}
            (None, None) if x == y => {}
            _ => return None,
        }
    }
    None
}

fn field_kinds<'a>(
    schema: &serde_json::Map<String, Value>,
    lookup: impl Fn(&str) -> Option<&'a Value>,
) -> BTreeMap<String, FieldKind> {
    let Some(props) = schema.get("properties").and_then(Value::as_object) else {
        return BTreeMap::new();
    };
    props.iter().map(|(name, prop)| (name.clone(), kind_of(prop, &lookup, 0))).collect()
}

fn kind_of<'a>(
    schema: &Value,
    lookup: &impl Fn(&str) -> Option<&'a Value>,
    depth: u8,
) -> FieldKind {
    if depth > 8 {
        return FieldKind::String;
    }
    if let Some(target) = schema.get("$ref").and_then(Value::as_str) {
        let name = target.rsplit('/').next().unwrap_or(target);
        return lookup(name)
            .map_or(FieldKind::String, |resolved| kind_of(resolved, lookup, depth + 1));
    }
    for key in ["oneOf", "anyOf"] {
        if let Some(variants) = schema.get(key).and_then(Value::as_array) {
            let non_null =
                variants.iter().find(|v| v.get("type").and_then(Value::as_str) != Some("null"));
            return non_null.map_or(FieldKind::String, |v| kind_of(v, lookup, depth + 1));
        }
    }
    let types: BTreeSet<&str> = match schema.get("type") {
        Some(Value::String(t)) => BTreeSet::from([t.as_str()]),
        Some(Value::Array(ts)) => ts.iter().filter_map(Value::as_str).collect(),
        _ => BTreeSet::new(),
    };
    if types.contains("array") {
        let items = schema
            .get("items")
            .map_or(FieldKind::String, |items| kind_of(items, lookup, depth + 1));
        FieldKind::Array(Box::new(items))
    } else if types.contains("integer") {
        FieldKind::Integer
    } else if types.contains("number") {
        FieldKind::Number
    } else if types.contains("boolean") {
        FieldKind::Boolean
    } else {
        FieldKind::String
    }
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};
    use utoipa::ToSchema;

    use super::*;
    use crate::ops::Level;
    use crate::validate::Validate;

    #[derive(Debug, Deserialize, ToSchema)]
    #[expect(dead_code, reason = "fields exist for their schema")]
    struct In {
        workspace_id: String,
        project_id: String,
        limit: Option<u32>,
        tags: Vec<String>,
        flag: bool,
    }
    impl Validate for In {}

    #[derive(Debug, Serialize, ToSchema)]
    struct Out {
        ok: bool,
    }

    macro_rules! op {
        ($name:ident, $id:literal, $method:expr, $path:literal, $access:expr) => {
            op!($name, $id, $method, $path, $access, In, Out, Success::Ok);
        };
        ($name:ident, $id:literal, $method:expr, $path:literal, $access:expr, $in:ty, $out:ty, $success:expr) => {
            struct $name;
            impl Operation for $name {
                type Input = $in;
                type Output = $out;
                const ID: &'static str = $id;
                const METHOD: Method = $method;
                const PATH: &'static str = $path;
                const ACCESS: Access = $access;
                const SUMMARY: &'static str = "test";
                const SUCCESS: Success = $success;
                fn call(
                    &self,
                    _cx: OpCtx,
                    _input: Self::Input,
                ) -> impl Future<Output = Result<Self::Output, ApiError>> + Send {
                    std::future::ready(Err(ApiError::NotFound))
                }
            }
        };
    }

    const READ: Access = Access::Workspace(Level::Read);
    const PROJECT: Access = Access::Project(Level::Read);

    op!(List, "things.list", Method::Get, "/workspaces/{workspace_id}/things", READ);
    op!(Again, "things.list", Method::Post, "/workspaces/{workspace_id}/other", READ);
    op!(SameRoute, "things.list2", Method::Get, "/workspaces/{workspace_id}/things", READ);
    op!(Renamed, "things.get", Method::Get, "/workspaces/{id}/things/x", READ);
    op!(NoWorkspace, "things.top", Method::Get, "/things", READ);
    op!(NoProject, "things.proj", Method::Get, "/workspaces/{workspace_id}/proj", PROJECT);
    op!(
        MissingParam,
        "things.one",
        Method::Get,
        "/workspaces/{workspace_id}/things/{thing_id}",
        READ
    );
    op!(
        BadNoContent,
        "things.del",
        Method::Delete,
        "/workspaces/{workspace_id}/del",
        READ,
        In,
        Out,
        Success::NoContent
    );
    op!(
        NoContentOut,
        "things.del2",
        Method::Delete,
        "/workspaces/{workspace_id}/del2",
        READ,
        In,
        NoContent,
        Success::Ok
    );

    const MODULE_PATH: &str = "/workspaces/{workspace_id}/projects/{project_id}/widgets";
    op!(
        WidgetsRoot,
        "widgets.list",
        Method::Get,
        "/workspaces/{workspace_id}/projects/{project_id}/widgets",
        PROJECT
    );
    op!(
        WidgetsBelow,
        "widgets.get",
        Method::Get,
        "/workspaces/{workspace_id}/projects/{project_id}/widgets/{widget_id}/x",
        PROJECT,
        WidgetIn,
        Out,
        Success::Ok
    );
    op!(
        WidgetsPublic,
        "widgets.hello",
        Method::Get,
        "/workspaces/{workspace_id}/projects/{project_id}/widgets/hello",
        Access::Public
    );
    op!(
        Elsewhere,
        "widgets.top",
        Method::Get,
        "/workspaces/{workspace_id}/projects/{project_id}/gadgets",
        PROJECT
    );
    op!(
        Sibling,
        "widgets.sib",
        Method::Get,
        "/workspaces/{workspace_id}/projects/{project_id}/widgetsx",
        PROJECT
    );
    op!(TopLevel, "widgets.flat", Method::Get, "/workspaces/{workspace_id}/widgets", READ);
    op!(
        WorkspaceAccess,
        "widgets.ws",
        Method::Get,
        "/workspaces/{workspace_id}/projects/{project_id}/widgets/ws",
        READ
    );
    op!(
        UserAccess,
        "widgets.user",
        Method::Get,
        "/workspaces/{workspace_id}/projects/{project_id}/widgets/user",
        Access::User
    );

    #[derive(Debug, Deserialize, ToSchema)]
    #[expect(dead_code, reason = "fields exist for their schema")]
    #[expect(clippy::struct_field_names, reason = "the fields are path params")]
    struct WidgetIn {
        workspace_id: String,
        project_id: String,
        widget_id: String,
    }
    impl Validate for WidgetIn {}

    fn registry() -> Registry {
        let mut registry = Registry::default();
        registry.add(Owner::Core, List).unwrap();
        registry
    }

    fn rejects<O: Operation>(owner: Owner, op: O) -> String {
        format!("{:#}", registry().add(owner, op).unwrap_err())
    }

    #[test]
    fn rejects_bad_registrations() {
        let core = Owner::Core;
        insta::assert_snapshot!(rejects(core, Again), @"registering operation things.list: duplicate operation ID");
        insta::assert_snapshot!(rejects(core, SameRoute), @"registering operation things.list2: get /workspaces/{workspace_id}/things is already operation things.list");
        insta::assert_snapshot!(rejects(core, Renamed), @"registering operation things.get: path /workspaces/{id}/things/x names a param {id} where /workspaces/{workspace_id}/things (operation things.list) names {workspace_id}");
        insta::assert_snapshot!(rejects(core, NoWorkspace), @"registering operation things.top: workspace operations need {workspace_id} in the path");
        insta::assert_snapshot!(rejects(core, NoProject), @"registering operation things.proj: project operations need {workspace_id} and {project_id} in the path");
        insta::assert_snapshot!(rejects(core, MissingParam), @"operation things.one: path param {thing_id} is not a field of the input");
        insta::assert_snapshot!(rejects(core, BadNoContent), @"registering operation things.del: Success::NoContent and the NoContent output go together");
        insta::assert_snapshot!(rejects(core, NoContentOut), @"registering operation things.del2: Success::NoContent and the NoContent output go together");
    }

    #[test]
    fn module_operations_stay_under_their_project_prefix() {
        let widgets = Owner::Module("widgets");
        insta::assert_snapshot!(rejects(widgets, Elsewhere), @"registering operation widgets.top: module widgets paths must be /workspaces/{workspace_id}/projects/{project_id}/widgets or below it");
        insta::assert_snapshot!(rejects(widgets, Sibling), @"registering operation widgets.sib: module widgets paths must be /workspaces/{workspace_id}/projects/{project_id}/widgets or below it");
        insta::assert_snapshot!(rejects(widgets, TopLevel), @"registering operation widgets.flat: module widgets operations use project or public access, not workspace:read");
        insta::assert_snapshot!(rejects(widgets, WorkspaceAccess), @"registering operation widgets.ws: module widgets operations use project or public access, not workspace:read");
        insta::assert_snapshot!(rejects(widgets, UserAccess), @"registering operation widgets.user: module widgets operations use project or public access, not user");
    }

    #[test]
    fn module_operations_may_use_the_prefix_and_anything_below() {
        let mut registry = Registry::default();
        let widgets = Owner::Module("widgets");
        registry.add(widgets, WidgetsRoot).unwrap();
        registry.add(widgets, WidgetsBelow).unwrap();
        registry.add(widgets, WidgetsPublic).unwrap();
        assert_eq!(MODULE_PATH, WidgetsRoot::PATH, "the prefix itself");
        let modules: Vec<_> = registry.ops().map(|op| (op.id, op.module)).collect();
        assert_eq!(
            modules,
            [("widgets.get", "widgets"), ("widgets.hello", "widgets"), ("widgets.list", "widgets")],
            "each operation records its module"
        );
    }

    struct Nobody;

    impl crate::module::PublicResolver for Nobody {
        fn resolve<'a>(
            &'a self,
            _platform: &'a Platform,
            _key: &'a str,
        ) -> futures::future::BoxFuture<'a, anyhow::Result<Option<crate::module::PublicTarget>>>
        {
            Box::pin(std::future::ready(Ok(None)))
        }
    }

    fn alias_error(
        registry: &mut Registry,
        owner: Owner,
        id: &'static str,
        path: &'static str,
    ) -> String {
        format!("{:#}", registry.add_alias(owner, id, path, Arc::new(Nobody)).unwrap_err())
    }

    #[test]
    fn aliases_need_a_project_operation_of_the_same_owner_with_one_entity_param() {
        let widgets = Owner::Module("widgets");
        let mut registry = Registry::default();
        registry.add(widgets, WidgetsRoot).unwrap();
        registry.add(widgets, WidgetsBelow).unwrap();
        registry.add(widgets, WidgetsPublic).unwrap();
        registry.add(Owner::Core, List).unwrap();
        let good = "/widgets/{widget_id}/x";
        for (owner, id, path, expected) in [
            (widgets, "widgets.nope", good, "no such operation"),
            (Owner::Core, "widgets.get", good, "belongs to widgets"),
            (Owner::Core, "things.list", good, "only project operations"),
            (widgets, "widgets.hello", good, "only project operations"),
            (widgets, "widgets.list", good, "needs exactly one entity param"),
            (widgets, "widgets.get", "/widgets/{other}/x", "exactly the param {widget_id}"),
            (widgets, "widgets.get", "/gadgets/{widget_id}", "must start with /widgets/"),
        ] {
            let message = alias_error(&mut registry, owner, id, path);
            assert!(message.contains(expected), "{id} {path}: {message}");
        }
        registry.add_alias(widgets, "widgets.get", good, Arc::new(Nobody)).unwrap();
        let again = alias_error(&mut registry, widgets, "widgets.get", good);
        assert!(again.contains("already an alias"), "{again}");
        assert_eq!(registry.aliases().len(), 1, "only the good alias registered");
    }

    #[test]
    fn core_operations_record_core_as_their_module() {
        let registry = registry();
        assert_eq!(registry.ops().next().map(|op| op.module), Some("core"), "core");
    }

    #[test]
    fn records_field_kinds() {
        let registry = registry();
        let kinds = &registry.get("things.list").unwrap().field_kinds;
        assert_eq!(kinds["limit"], FieldKind::Integer, "Option<u32>");
        assert_eq!(kinds["tags"], FieldKind::Array(Box::new(FieldKind::String)), "Vec<String>");
        assert_eq!(kinds["flag"], FieldKind::Boolean, "bool");
        assert_eq!(kinds["workspace_id"], FieldKind::String, "String");
    }

    #[test]
    fn param_conflicts() {
        assert_eq!(param_conflict("/a/{x}/b", "/a/{y}"), Some(("x", "y")), "same position");
        assert_eq!(param_conflict("/a/{x}/b", "/a/{x}/c"), None, "same name");
        assert_eq!(param_conflict("/a/{x}", "/b/{y}"), None, "different prefix");
        assert_eq!(param_conflict("/a/me", "/a/{y}"), None, "static beside a param");
    }
}
