//! The `Module` trait.

use std::fmt;

use futures::future::BoxFuture;
use sqlx::migrate::Migrator;

use super::ModuleContext;
use crate::app::Platform;

/// A feature module: its migrations, operations and routes.
pub trait Module: Send + Sync + fmt::Debug + 'static {
    /// The module name: lowercase letters, digits and `_`, starting with a
    /// letter. It is the config key (`modules.<name>`), the feature name an
    /// admin turns off, the operation path prefix and the route nest
    /// (`/m/<name>`).
    fn name(&self) -> &'static str;

    /// One line for the feature list, saying what turning the module off
    /// hides.
    fn describe(&self) -> &'static str;

    /// The module's migrations, usually `sqlx::migrate!()`. Versions must be
    /// unique across core and every module.
    fn migrations(&self) -> Option<Migrator> {
        None
    }

    /// Declares everything the module provides. It must not do I/O, and must
    /// register the same operations whatever the config says, so
    /// `openapi.json` is the same on every install. Operations reach the
    /// database at call time through `OpCtx::platform()`.
    ///
    /// # Errors
    ///
    /// Anything that should stop the app from starting, such as a registration conflict.
    fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()>;

    /// Runs once as the app starts, after migrations and before it serves,
    /// for data upgrades that need runtime state a SQL migration can't see.
    /// It must be idempotent.
    ///
    /// # Errors
    ///
    /// Anything that should stop the app from starting.
    fn startup<'a>(&'a self, _platform: &'a Platform) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async { Ok(()) })
    }

    /// Adds sample rows to the project `seed` names, for development and
    /// end-to-end tests. Modules run in registration order, so a module
    /// that needs another's rows must come after it. Write rows through the
    /// module's own store functions, and describe them with
    /// [`Seed::record`](crate::seed::Seed::record).
    ///
    /// # Errors
    ///
    /// Anything that makes the sample data unusable.
    #[cfg(feature = "test-hooks")]
    fn seed<'a>(
        &'a self,
        _db: &'a crate::db::Db,
        _seed: &'a mut crate::seed::Seed,
    ) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async { Ok(()) })
    }
}
