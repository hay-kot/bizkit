//! What a module registers into, and the registration of every module.

use std::collections::BTreeMap;
use std::time::Duration;

use anyhow::{Context as _, bail};
use serde::de::DeserializeOwned;

use super::{Module, PublicResolver, PublicRoutes};
use crate::core_module::CoreModule;
use crate::hooks::{
    HookKind, HookPoint, HookRegistry, HookRunner, HookSource, MAX_SYNC_BUDGET, RESERVED_NAMES,
    RegisteredCapability, ScriptCapability, TargetCleanup, TargetKind, TargetResolver,
};
use crate::jobs::{
    Event, EventFanOut, Handlers, Job, JobHandler, PeriodicHandler, Subscriber, check_lane_owner,
};
use crate::ops::{Operation, Owner, Registry};

/// Prefixes core's own routes use, so a module can't claim them.
const RESERVED_PREFIXES: [&str; 5] = ["/api", "/mcp", "/m", "/auth", "/healthz"];

/// Everything modules registered.
#[derive(Debug, Default)]
pub(crate) struct Registration {
    pub(crate) registry: Registry,
    pub(crate) routes: Vec<ModuleRoutes>,
    pub(crate) public: Vec<PublicRoutes>,
    /// Each tenant table with the module that named it.
    pub(crate) tenant_tables: Vec<(&'static str, &'static str)>,
    pub(crate) handlers: Handlers,
    pub(crate) hooks: HookRegistry,
}

/// A module's authenticated raw routes and their docs.
#[derive(Debug)]
pub(crate) struct ModuleRoutes {
    pub(crate) module: &'static str,
    pub(crate) router: axum::Router,
    pub(crate) docs: serde_json::Value,
}

impl ModuleRoutes {
    /// Where the router nests.
    pub(crate) fn nest(&self) -> String {
        format!("/m/{}", self.module)
    }
}

/// The registration API a module's [`Module::register`] gets.
#[derive(Debug)]
pub struct ModuleContext<'a> {
    module: &'static str,
    owner: Owner,
    /// The module's config section; `None` in a spec-only context.
    config: Option<&'a serde_json::Value>,
    registration: &'a mut Registration,
}

impl<'a> ModuleContext<'a> {
    pub(crate) const fn new(
        owner: Owner,
        config: Option<&'a serde_json::Value>,
        registration: &'a mut Registration,
    ) -> Self {
        let module = match owner {
            Owner::Core => "core",
            Owner::Module(name) => name,
        };
        Self { module, owner, config, registration }
    }

    /// The module's `modules.<name>` config section. An absent section and
    /// the spec-only context (`bizkit openapi`) give `T::default()`.
    ///
    /// # Errors
    ///
    /// When the section doesn't deserialize into `T`.
    pub fn config<T: DeserializeOwned + Default>(&self) -> anyhow::Result<T> {
        match self.config {
            None | Some(serde_json::Value::Null) => Ok(T::default()),
            Some(value) => serde_json::from_value(value.clone())
                .with_context(|| format!("reading config section modules.{}", self.module)),
        }
    }

    /// Registers an operation. A module's paths start with
    /// `/workspaces/{workspace_id}/projects/{project_id}/<module>`, and its
    /// access is `Project` unless it is `Public`.
    ///
    /// # Errors
    ///
    /// When the registry rejects the operation; see `Registry::add`.
    pub fn op<O: Operation>(&mut self, op: O) -> anyhow::Result<()> {
        self.registration.registry.add(self.owner, op)
    }

    /// Gives a project operation of this module a second route at `path`
    /// under `/api/v1`, for callers that know one entity ID but not its
    /// workspace and project, such as `/feeds/{feed_id}/events`. `path`
    /// starts with `/<module>/` and has one param, the operation's entity
    /// param. `resolver` turns that ID into the entity's workspace and
    /// project (`PublicTarget::entity_id` is unused). The request then runs
    /// the operation's own access check on them, so a token of another
    /// workspace gets the 404 it gets on the long path. Aliases stay out of
    /// MCP.
    ///
    /// # Errors
    ///
    /// When the operation isn't this module's project operation with one
    /// entity param, or the path doesn't fit; see `Registry::add_alias`.
    pub fn op_alias(
        &mut self,
        op_id: &'static str,
        path: &'static str,
        resolver: impl PublicResolver,
    ) -> anyhow::Result<()> {
        self.registration.registry.add_alias(self.owner, op_id, path, std::sync::Arc::new(resolver))
    }

    /// Adds authenticated raw routes, nested at `/m/<module>`, such as a CSV
    /// download. `docs` describes them with paths relative to the nest.
    /// Handlers get the [`Platform`](crate::Platform) as `Extension<Platform>`
    /// and the caller as `Option<Extension<Principal>>`, and must run the same
    /// access check operations do: see
    /// [`authorize_project_route`](crate::ops::authorize_project_route).
    ///
    /// # Errors
    ///
    /// When the module already registered routes, or the docs don't serialize.
    pub fn routes(
        &mut self,
        router: axum::Router,
        docs: utoipa::openapi::OpenApi,
    ) -> anyhow::Result<()> {
        let module = self.module;
        if self.registration.routes.iter().any(|routes| routes.module == module) {
            bail!("module {module} registered routes twice");
        }
        let docs = serde_json::to_value(docs).context("serializing route docs")?;
        self.registration.routes.push(ModuleRoutes { module, router, docs });
        Ok(())
    }

    /// Adds routes that third-party pages call, nested at `prefix` (one word
    /// such as `/f`). They sit outside authentication. The first path segment
    /// after the prefix is a key: core asks `resolver` who owns it, answers
    /// 404 for an unknown key and while the module's feature is off in the
    /// owner's workspace, and hands handlers the owner as an
    /// `Extension<PublicOwner>` next to an `Extension<Platform>`. `docs` paths are relative to the prefix.
    ///
    /// # Errors
    ///
    /// When the prefix isn't `/` and a lowercase word, is reserved by core or
    /// taken by another module, or the docs don't serialize.
    pub fn public_routes(
        &mut self,
        prefix: &'static str,
        router: axum::Router,
        resolver: impl PublicResolver,
        docs: utoipa::openapi::OpenApi,
    ) -> anyhow::Result<()> {
        let module = self.module;
        check_prefix(prefix)?;
        if let Some(taken) = self.registration.public.iter().find(|routes| routes.prefix == prefix)
        {
            bail!("public prefix {prefix} is already taken by module {}", taken.module);
        }
        let docs = serde_json::to_value(docs).context("serializing route docs")?;
        self.registration.public.push(PublicRoutes {
            module,
            prefix,
            router,
            resolver: std::sync::Arc::new(resolver),
            docs,
        });
        Ok(())
    }

    /// Registers the handler for job kind `J::KIND`. The kind and a
    /// non-default `J::LANE` start with the module name.
    ///
    /// # Errors
    ///
    /// When the kind or lane isn't the module's, the kind is already
    /// registered, or the timeout or lane concurrency is out of range.
    pub fn job<J: Job, H: JobHandler<J>>(&mut self, handler: H) -> anyhow::Result<()> {
        if !self.owns(J::KIND) {
            bail!(
                "module {} can't handle job kind {}: kinds must start with the module name",
                self.module,
                J::KIND
            );
        }
        check_lane_owner(self.module, self.is_core(), J::LANE, J::KIND)?;
        self.registration.handlers.add_job::<J, H>(handler)
    }

    /// Subscribes to event `E`. Each published event becomes one job per
    /// subscriber. A non-default `S::LANE` starts with the module name.
    ///
    /// # Errors
    ///
    /// When the subscriber name is already used for the event, the lane isn't
    /// the module's, or the timeout or lane concurrency is out of range.
    pub fn subscribe<E: Event, S: Subscriber<E>>(&mut self, subscriber: S) -> anyhow::Result<()> {
        check_lane_owner(self.module, self.is_core(), S::LANE, S::NAME)?;
        self.registration.handlers.add_subscriber::<E, S>(subscriber)
    }

    /// Runs `handler` about every `every`, in whichever process is free to,
    /// for as long as the server runs. It is maintenance across all
    /// workspaces, so it keeps running when a workspace turns the module's
    /// feature off. A run that fails is logged and waits a full interval.
    /// Names start with the module name, such as `forms.challenge_cleanup`.
    /// SQL that touches tenant tables without a scope needs the
    /// `-- unscoped: <reason>` comment.
    ///
    /// # Errors
    ///
    /// When the name isn't the module's, isn't lowercase words joined by `.`,
    /// `_` or `-`, or is registered already, or `every` is zero.
    pub fn periodic(
        &mut self,
        name: &'static str,
        every: Duration,
        handler: impl PeriodicHandler,
    ) -> anyhow::Result<()> {
        if !self.owns(name) {
            bail!(
                "module {} can't register periodic handler {name}: names must start with the module name",
                self.module
            );
        }
        self.registration.handlers.add_periodic(name, every, handler)
    }

    /// Adds a writer that runs inside every `Bus::publish`, after the
    /// subscriber deliveries. Only core may.
    ///
    /// # Errors
    ///
    /// When a module other than core calls it.
    pub fn event_fan_out(&mut self, fan_out: impl EventFanOut) -> anyhow::Result<()> {
        if !self.is_core() {
            bail!("module {} can't add an event fan-out: only core may", self.module);
        }
        self.registration.handlers.fan_outs.push(std::sync::Arc::new(fan_out));
        Ok(())
    }

    /// Declares a sync hook point. Its ID starts with the module name, its
    /// budget is above zero and at most [`MAX_SYNC_BUDGET`], and it can't
    /// declare `fetch`: a request must not wait on the network.
    ///
    /// # Errors
    ///
    /// When the point is async, its ID is taken or outside the module, its
    /// target kind is missing or isn't declared, its budget is out of range or it declares
    /// `fetch`.
    pub fn sync_hook(&mut self, point: HookPoint) -> anyhow::Result<()> {
        let HookKind::Sync { budget, .. } = point.kind else {
            bail!("hook point {} is async; declare it with async_hook", point.id);
        };
        if budget.is_zero() || budget > MAX_SYNC_BUDGET {
            bail!(
                "hook point {} has budget {budget:?}; it must be above zero and at most {MAX_SYNC_BUDGET:?}",
                point.id
            );
        }
        if point.caps.fetch {
            bail!("hook point {} is sync, so it can't declare fetch", point.id);
        }
        self.check_point(&point)?;
        self.registration.hooks.add_point(point);
        Ok(())
    }

    /// Declares an async hook point on event `E`. When an `E` is published,
    /// core asks `source` for the target and has the runner queue the
    /// scripts in the publisher's transaction. Runs rebuild their input
    /// through `source` too.
    ///
    /// # Errors
    ///
    /// When the point is sync, its event isn't `E`, `E` already has an async
    /// point, its ID is taken or outside the module, or its target kind isn't
    /// declared.
    pub fn async_hook<E: Event, S: HookSource<E>>(
        &mut self,
        point: HookPoint,
        source: S,
    ) -> anyhow::Result<()> {
        let HookKind::Async { event } = point.kind else {
            bail!("hook point {} is sync; declare it with sync_hook", point.id);
        };
        if event != E::NAME {
            bail!("hook point {} names event {event} but is declared for {}", point.id, E::NAME);
        }
        if let Some(other) = self.registration.hooks.async_point_for(event) {
            bail!("event {event} already has async hook point {}", other.id);
        }
        self.check_point(&point)?;
        self.registration.hooks.add_source::<E, S>(&point, source);
        self.registration.hooks.add_point(point);
        Ok(())
    }

    fn check_point(&self, point: &HookPoint) -> anyhow::Result<()> {
        if !self.owns(point.id) {
            bail!(
                "module {} can't declare hook point {}: IDs must start with the module name",
                self.module,
                point.id
            );
        }
        if self.registration.hooks.has_point(point.id) {
            bail!("hook point {} is already declared", point.id);
        }
        let Some(kind) = point.target else {
            bail!("hook point {} has no target kind; every point belongs to one", point.id);
        };
        if !self.registration.hooks.has_kind(kind.id) {
            bail!(
                "hook point {} targets {}, which isn't declared yet; call hook_target_kind first",
                point.id,
                kind.id
            );
        }
        Ok(())
    }

    /// Declares a kind of entity that owns scripts on this module's hook
    /// points. Declare it before the points that target it.
    ///
    /// # Errors
    ///
    /// When the kind's ID is taken or doesn't start with the module name.
    pub fn hook_target_kind(
        &mut self,
        kind: &'static TargetKind,
        resolver: impl TargetResolver,
    ) -> anyhow::Result<()> {
        if !self.owns(kind.id) {
            bail!(
                "module {} can't declare target kind {}: IDs must start with the module name",
                self.module,
                kind.id
            );
        }
        if self.registration.hooks.has_kind(kind.id) {
            bail!("target kind {} is already declared", kind.id);
        }
        self.registration.hooks.add_kind(kind, std::sync::Arc::new(resolver));
        Ok(())
    }

    /// Registers a cleanup that runs whenever any module deletes an entity
    /// that can own scripts, in the deleting transaction. Use it to drop rows
    /// that point at entities another module owns.
    pub fn on_target_deleted(&mut self, cleanup: impl TargetCleanup) {
        self.registration.hooks.add_cleanup(std::sync::Arc::new(cleanup));
    }

    /// Provides the runner that runs scripts for every hook point. Only one
    /// module may.
    ///
    /// # Errors
    ///
    /// When a runner is already registered.
    pub fn hook_runner(&mut self, runner: impl HookRunner) -> anyhow::Result<()> {
        if self.registration.hooks.has_runner() {
            bail!("module {} provides a hook runner, but one is already registered", self.module);
        }
        self.registration.hooks.set_runner(std::sync::Arc::new(runner));
        Ok(())
    }

    /// Offers host functions to scripts as `ctx.<name>`, without scripts
    /// depending on this module. Scripts call `await ctx.<name>.<method>(arg)`.
    /// Core hides the capability in a workspace where this module's feature is
    /// off, and on the points the capability's `available_on` refuses.
    ///
    /// # Errors
    ///
    /// When the name isn't a lowercase word (letters, digits and `_`, a
    /// letter first), is reserved (`log`, `secrets`, `fetch`) or taken, or
    /// the capability has no methods, a bad method name or a repeated one.
    pub fn script_capability(
        &mut self,
        name: &'static str,
        capability: impl ScriptCapability,
    ) -> anyhow::Result<()> {
        if !is_word(name, '_') || RESERVED_NAMES.contains(&name) {
            bail!(
                "script capability name {name:?} must be a lowercase word and not {RESERVED_NAMES:?}"
            );
        }
        if self.registration.hooks.has_capability(name) {
            bail!("script capability {name} is already registered");
        }
        let methods = capability.methods();
        if methods.is_empty() {
            bail!("script capability {name} has no methods");
        }
        let mut seen = Vec::new();
        for method in methods {
            if !is_word(method.name, '_') {
                bail!(
                    "method {:?} of script capability {name} must be a lowercase word",
                    method.name
                );
            }
            if seen.contains(&method.name) {
                bail!("script capability {name} has method {} twice", method.name);
            }
            seen.push(method.name);
        }
        self.registration.hooks.add_capability(RegisteredCapability {
            name,
            provider: (!self.is_core()).then_some(self.module),
            capability: std::sync::Arc::new(capability),
        });
        Ok(())
    }

    const fn is_core(&self) -> bool {
        matches!(self.owner, Owner::Core)
    }

    fn owns(&self, name: &str) -> bool {
        self.is_core()
            || name == self.module
            || name.strip_prefix(self.module).is_some_and(|rest| rest.starts_with(['.', '_', '-']))
    }

    /// Records the tables that hold tenant data, each with `workspace_id` and
    /// `project_id` columns. A lint will check every query against them.
    ///
    /// # Errors
    ///
    /// When a name isn't a plain table name or another module already named it.
    pub fn tenant_tables(&mut self, tables: &[&'static str]) -> anyhow::Result<()> {
        for &table in tables {
            if !is_word(table, '_') {
                bail!("tenant table {table:?} must be lowercase letters, digits and _");
            }
            if let Some((_, other)) =
                self.registration.tenant_tables.iter().find(|(name, _)| *name == table)
            {
                bail!("tenant table {table} is already named by module {other}");
            }
            self.registration.tenant_tables.push((table, self.module));
        }
        Ok(())
    }
}

/// True for lowercase letters and digits starting with a letter, with
/// `joiner` allowed inside.
fn is_word(text: &str, joiner: char) -> bool {
    text.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == joiner)
}

fn check_prefix(prefix: &str) -> anyhow::Result<()> {
    let Some(word) = prefix.strip_prefix('/') else {
        bail!("public prefix {prefix:?} must start with /");
    };
    if !is_word(word, '-') {
        bail!("public prefix {prefix:?} must be / and one lowercase word");
    }
    if RESERVED_PREFIXES.contains(&prefix) {
        bail!("public prefix {prefix} is reserved by core");
    }
    Ok(())
}

/// Registers core and then `modules` in order. `configs` is `None` for a
/// spec-only build, where every module sees its defaults.
pub(crate) fn register_all(
    modules: &[Box<dyn Module>],
    configs: Option<&BTreeMap<String, serde_json::Value>>,
) -> anyhow::Result<Registration> {
    let mut registration = Registration::default();
    let core = CoreModule;
    core.register(&mut ModuleContext::new(Owner::Core, None, &mut registration))
        .context("registering core")?;
    let mut seen = vec![core.name()];
    for module in modules {
        let name = module.name();
        if !is_word(name, '_') {
            bail!(
                "module name {name:?} must be lowercase letters, digits and _, starting with a letter"
            );
        }
        if seen.contains(&name) {
            bail!("module {name} is listed twice or named like core");
        }
        seen.push(name);
        let config = configs.map(|configs| configs.get(name).unwrap_or(&serde_json::Value::Null));
        module
            .register(&mut ModuleContext::new(Owner::Module(name), config, &mut registration))
            .with_context(|| format!("registering module {name}"))?;
    }
    Ok(registration)
}
