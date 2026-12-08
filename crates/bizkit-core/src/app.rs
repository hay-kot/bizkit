//! The application: platform state, registration and the router.

mod router;

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context as _, bail};
use tokio_util::sync::CancellationToken;

use crate::config::Config;
use crate::db::{Db, Owned};
use crate::module::{Module, Registration, register_all};
use crate::ops::{AccessLookup, Registry, SqlAccess};
use crate::time::{Clock, SystemClock, UnixMillis};

/// A compiled-in module, as the feature list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleInfo {
    /// The module name.
    pub name: &'static str,
    /// One line saying what the module provides.
    pub description: &'static str,
}

/// Shared platform state. Cheap to clone; operations and resolvers reach it
/// through [`crate::ops::OpCtx::platform`].
#[derive(Debug, Clone)]
pub struct Platform(Arc<PlatformInner>);

#[derive(Debug)]
struct PlatformInner {
    config: Config,
    db: Db,
    clock: Arc<dyn Clock>,
    registry: Arc<Registry>,
    access: Arc<dyn AccessLookup>,
    modules: Vec<ModuleInfo>,
    shutdown: CancellationToken,
}

impl Platform {
    /// The config the app was built with.
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.0.config
    }

    /// The database.
    #[must_use]
    pub fn db(&self) -> &Db {
        &self.0.db
    }

    /// The clock. Read the time through it, never from the system.
    #[must_use]
    pub fn clock(&self) -> &Arc<dyn Clock> {
        &self.0.clock
    }

    /// The current time.
    #[must_use]
    pub fn now(&self) -> UnixMillis {
        self.0.clock.now()
    }

    /// The operation registry.
    #[must_use]
    pub fn registry(&self) -> &Registry {
        &self.0.registry
    }

    pub(crate) fn registry_arc(&self) -> &Arc<Registry> {
        &self.0.registry
    }

    /// Answers the questions authorization asks of tenancy.
    #[must_use]
    pub fn access(&self) -> &dyn AccessLookup {
        self.0.access.as_ref()
    }

    /// The compiled-in modules, core excluded, in registration order.
    #[must_use]
    pub fn modules(&self) -> &[ModuleInfo] {
        &self.0.modules
    }

    /// Fires when [`Platform::begin_shutdown`] runs. Long-lived work such as
    /// the MCP sessions stops when it does.
    #[must_use]
    pub fn shutdown_token(&self) -> CancellationToken {
        self.0.shutdown.child_token()
    }

    /// Tells long-lived work to stop. Call it when the server starts to shut
    /// down.
    pub fn begin_shutdown(&self) {
        self.0.shutdown.cancel();
    }
}

/// What a caller may swap when it builds the app. The defaults are the real
/// clock and tenancy read from the database.
#[derive(Debug, Clone)]
pub struct AppOptions {
    /// The clock the platform reads.
    pub clock: Arc<dyn Clock>,
    /// The answers authorization asks of tenancy. `None` reads the database.
    pub access: Option<Arc<dyn AccessLookup>>,
}

impl Default for AppOptions {
    fn default() -> Self {
        Self { clock: Arc::new(SystemClock), access: None }
    }
}

/// The app, ready to serve.
#[derive(Debug)]
pub struct App {
    /// API, MCP, health check, module and public routes. The binary adds the
    /// web app fallback.
    pub router: axum::Router,
    /// The shared state.
    pub platform: Platform,
}

/// Core's migrations, then each module's.
#[must_use]
pub fn migrators(modules: &[Box<dyn Module>]) -> Vec<Owned> {
    let mut migrators = vec![Owned::new("core", sqlx::migrate!())];
    migrators.extend(
        modules
            .iter()
            .filter_map(|module| module.migrations().map(|m| Owned::new(module.name(), m))),
    );
    migrators
}

/// The OpenAPI document built from registration alone: no config, no
/// database. `bizkit openapi` and `gen:check` use it.
///
/// # Errors
///
/// When a module fails to register.
pub fn openapi(modules: &[Box<dyn Module>]) -> anyhow::Result<serde_json::Value> {
    let registration = register_all(modules, None)?;
    router::spec_json(&registration)
}

impl App {
    /// Registers core then `modules` in order, opens the database in
    /// `config.data_dir`, runs core then module migrations, runs each
    /// module's startup and builds the router.
    ///
    /// # Errors
    ///
    /// When the config is invalid, `modules` in the config names a module that
    /// isn't compiled in, a module fails to register or start, the database
    /// can't open, or a migration fails.
    pub async fn build(
        config: Config,
        modules: Vec<Box<dyn Module>>,
        options: AppOptions,
    ) -> anyhow::Result<Self> {
        config.validate()?;
        let names: Vec<&str> = modules.iter().map(|module| module.name()).collect();
        for key in config.modules.keys() {
            if !names.contains(&key.as_str()) {
                bail!(
                    "config modules.{key} names no compiled-in module (have: {})",
                    if names.is_empty() { "none".to_owned() } else { names.join(", ") }
                );
            }
        }
        let registration = register_all(&modules, Some(&config.modules))?;
        let db = open_db(&config.data_dir, &modules).await?;

        let Registration { registry, routes, public, .. } = registration;
        let infos = modules
            .iter()
            .map(|module| ModuleInfo { name: module.name(), description: module.describe() })
            .collect();
        let access = options.access.unwrap_or_else(|| Arc::new(SqlAccess::new(db.clone())));
        let platform = Platform(Arc::new(PlatformInner {
            config,
            db,
            clock: options.clock,
            registry: Arc::new(registry),
            access,
            modules: infos,
            shutdown: CancellationToken::new(),
        }));
        for module in &modules {
            module
                .startup(&platform)
                .await
                .with_context(|| format!("starting module {}", module.name()))?;
        }
        let router = router::build(&platform, &routes, &public);
        Ok(Self { router, platform })
    }
}

async fn open_db(data_dir: &Path, modules: &[Box<dyn Module>]) -> anyhow::Result<Db> {
    std::fs::create_dir_all(data_dir)
        .with_context(|| format!("creating {}", data_dir.display()))?;
    let db = Db::open(&data_dir.join("bizkit.db")).await?;
    db.migrate(migrators(modules)).await?;
    Ok(db)
}

#[cfg(test)]
mod tests;
