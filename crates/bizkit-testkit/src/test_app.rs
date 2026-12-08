//! A real app on a temp-dir database, with a fake clock.

#![expect(clippy::panic, reason = "test setup that fails should fail the test")]

use std::path::Path;
use std::sync::Arc;

use axum_test::TestServer;
use bizkit_core::time::{Clock, FakeClock, UnixMillis};
use bizkit_core::{App, AppOptions, Config, Module, Platform};
use tempfile::TempDir;

use crate::mcp_client::McpClient;
use crate::spec_client::{SpecChecker, SpecClient};

/// The public URL test apps run under.
pub const BASE_URL: &str = "http://localhost:8484";

/// 2026-12-08T00:00:00Z, where every test clock starts.
const START: UnixMillis = UnixMillis(1_796_688_000_000);

/// A running test app.
#[derive(Debug)]
pub struct TestApp {
    /// The app's clock. Move it to test expiry.
    pub clock: Arc<FakeClock>,
    app: App,
    server: Arc<TestServer>,
    checker: Arc<SpecChecker>,
    dir: TempDir,
}

/// Configures a [`TestApp`].
#[derive(Debug)]
pub struct TestAppBuilder {
    config: Config,
    modules: Vec<Box<dyn Module>>,
}

impl TestAppBuilder {
    /// Changes the config before the app builds.
    #[must_use]
    pub fn config(mut self, f: impl FnOnce(&mut Config)) -> Self {
        f(&mut self.config);
        self
    }

    /// Adds a module after core.
    #[must_use]
    pub fn module(mut self, module: impl Module) -> Self {
        self.modules.push(Box::new(module));
        self
    }

    /// Builds and starts the app.
    ///
    /// # Panics
    ///
    /// When the app fails to build.
    pub async fn build(self) -> TestApp {
        let dir = tempfile::tempdir().unwrap_or_else(|err| panic!("creating a temp dir: {err}"));
        let mut config = self.config;
        config.data_dir = dir.path().to_path_buf();
        let clock = Arc::new(FakeClock::new(START));
        let spec = bizkit_core::openapi(&self.modules)
            .unwrap_or_else(|err| panic!("building the OpenAPI document: {err:#}"));
        let shared_clock: Arc<dyn Clock> = Arc::<FakeClock>::clone(&clock);
        let options = AppOptions { clock: shared_clock, ..AppOptions::default() };
        let app = App::build(config, self.modules, options)
            .await
            .unwrap_or_else(|err| panic!("building the app: {err:#}"));
        let server = Arc::new(TestServer::new(app.router.clone()));
        TestApp { clock, app, server, checker: Arc::new(SpecChecker::new(spec)), dir }
    }
}

impl TestApp {
    /// An app with core only and the default test config.
    ///
    /// # Panics
    ///
    /// When the app fails to build.
    pub async fn new() -> Self {
        Self::builder().build().await
    }

    /// A builder with the default test config: `public_url` is
    /// [`BASE_URL`].
    ///
    /// # Panics
    ///
    /// Never: the base URL is a valid constant.
    #[must_use]
    pub fn builder() -> TestAppBuilder {
        let public_url = BASE_URL.parse().unwrap_or_else(|err| panic!("{err}"));
        let config = Config { public_url: Some(public_url), ..Config::default() };
        TestAppBuilder { config, modules: Vec::new() }
    }

    /// The platform, for reading the database and config.
    #[must_use]
    pub const fn platform(&self) -> &Platform {
        &self.app.platform
    }

    /// The temp data dir.
    #[must_use]
    pub fn data_dir(&self) -> &Path {
        self.dir.path()
    }

    /// An anonymous client.
    #[must_use]
    pub fn client(&self) -> SpecClient {
        SpecClient::anonymous(
            Arc::clone(&self.server),
            Arc::clone(&self.checker),
            BASE_URL.to_owned(),
        )
    }

    /// A client that sends `secret` as a bearer API token.
    #[must_use]
    pub fn with_token(&self, secret: &str) -> SpecClient {
        self.client().with_bearer(secret)
    }

    /// An MCP client sending `secret` as a bearer API token, or none.
    #[must_use]
    pub fn mcp(&self, secret: Option<&str>) -> McpClient {
        McpClient::new(Arc::clone(&self.server), secret.map(ToOwned::to_owned))
    }
}
