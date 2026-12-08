//! What a module registers into, and the registration of every module.

use std::collections::BTreeMap;

use anyhow::{Context as _, bail};
use serde::de::DeserializeOwned;

use super::{Module, PublicResolver, PublicRoutes};
use crate::core_module::CoreModule;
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

    /// Adds authenticated raw routes, nested at `/m/<module>`, such as a CSV
    /// download. `docs` describes them with paths relative to the nest.
    /// Handlers must run the same access check operations do.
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
    /// `Extension<PublicOwner>`. `docs` paths are relative to the prefix.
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
