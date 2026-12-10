//! A real app on a temp-dir database, with a fake clock.

#![expect(clippy::panic, reason = "test setup that fails should fail the test")]

use std::path::Path;
use std::sync::Arc;

use axum_test::TestServer;
use bizkit_core::auth::fake_issuer::{FakeIssuer, MOUNT_PATH};
use bizkit_core::config::{EmailConfig, GoogleConfig, MailTransport, PolicyConfig};
use bizkit_core::egress::HttpClient;
use bizkit_core::jobs::RunStats;
use bizkit_core::mail::AuthMail;
use bizkit_core::secrets::SecretKey;
use bizkit_core::time::{Clock, FakeClock, UnixMillis};
use bizkit_core::{App, AppOptions, Config, Module, Platform};
use tempfile::TempDir;

use crate::mcp_client::McpClient;
use crate::spec_client::{SpecChecker, SpecClient};

/// The instance secrets key every test app uses: 32 bytes in base64.
pub const TEST_SECRETS_KEY: &str = "dGVzdC1rZXktZm9yLWJpemtpdC10ZXN0cy0wMDAwMDA=";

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
    issuer: FakeIssuer,
    dir: TempDir,
}

/// Configures a [`TestApp`].
#[derive(Debug)]
pub struct TestAppBuilder {
    config: Config,
    modules: Vec<Box<dyn Module>>,
    http: Option<Arc<dyn HttpClient>>,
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

    /// Turns on email sign-in with the in-memory mailbox as transport and
    /// these policies.
    #[must_use]
    pub fn email_sign_in(self, policies: Vec<PolicyConfig>) -> Self {
        self.config(|config| {
            config.auth.email = Some(EmailConfig {
                from: "bizkit <signin@bizkit.test>".to_owned(),
                transport: MailTransport::TestSink {},
                key_ttl_minutes: 15,
                policies,
            });
        })
    }

    /// Sets the client scripts fetch through, such as a `RecordingHttp`.
    #[must_use]
    pub fn http(mut self, http: Arc<dyn HttpClient>) -> Self {
        self.http = Some(http);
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
        // A test that changes `public_url` (to https, say) keeps the fake
        // issuer at the new address.
        let public =
            config.public_url.as_ref().map(|url| url.as_str().trim_end_matches('/').to_owned());
        if let (Some(google), Some(public)) = (config.auth.google.as_mut(), public)
            && google.issuer.ends_with(MOUNT_PATH)
        {
            google.issuer = format!("{public}{MOUNT_PATH}");
        }
        let issuer_url = config
            .auth
            .google
            .as_ref()
            .map_or_else(|| format!("{BASE_URL}{MOUNT_PATH}"), |google| google.issuer.clone());
        let issuer = FakeIssuer::new(&issuer_url)
            .unwrap_or_else(|err| panic!("building the fake issuer: {err:#}"));
        let clock = Arc::new(FakeClock::new(START));
        let spec = bizkit_core::openapi(&self.modules)
            .unwrap_or_else(|err| panic!("building the OpenAPI document: {err:#}"));
        let shared_clock: Arc<dyn Clock> = Arc::<FakeClock>::clone(&clock);
        let options = AppOptions {
            clock: shared_clock,
            secrets_key: Some(
                SecretKey::from_base64(TEST_SECRETS_KEY)
                    .unwrap_or_else(|err| panic!("the test secrets key: {err:#}")),
            ),
            google_client_secret: Some("test-secret".to_owned()),
            oidc_http: Some(issuer.http_client()),
            fake_issuer: Some(issuer.clone()),
            http: self.http,
            ..AppOptions::default()
        };
        let app = App::build(config, self.modules, options)
            .await
            .unwrap_or_else(|err| panic!("building the app: {err:#}"));
        let server = Arc::new(TestServer::new(app.router.clone()));
        TestApp { clock, app, server, checker: Arc::new(SpecChecker::new(spec)), issuer, dir }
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
        let google = GoogleConfig {
            client_id: "test-client".to_owned(),
            client_secret_env: "GOOGLE_CLIENT_SECRET".to_owned(),
            allowed_domains: vec!["example.com".to_owned()],
            issuer: format!("{BASE_URL}{MOUNT_PATH}"),
        };
        let mut config = Config { public_url: Some(public_url), ..Config::default() };
        config.auth.google = Some(google);
        TestAppBuilder { config, modules: Vec::new(), http: None }
    }

    /// The platform, for reading the database and config.
    #[must_use]
    pub const fn platform(&self) -> &Platform {
        &self.app.platform
    }

    /// Runs every job that is due now, one at a time, and says what happened.
    /// The background worker does not run in tests, so queued jobs wait for
    /// this. A failed job comes due again after its backoff: move
    /// [`TestApp::clock`] forward, then call this again.
    ///
    /// # Panics
    ///
    /// When claiming or finishing a job fails.
    pub async fn run_jobs(&self) -> RunStats {
        self.app
            .platform
            .worker()
            .run_due()
            .await
            .unwrap_or_else(|err| panic!("running jobs: {err:#}"))
    }

    /// Waits for the email sign-in work started so far. Call it before any
    /// assertion about the mailbox, including "no mail came".
    pub async fn sign_in_work_done(&self) {
        self.app.platform.sign_in_work_done().await;
    }

    /// The mail the test mailbox holds for `to`, oldest first.
    ///
    /// # Panics
    ///
    /// When the app has no `test_sink` email transport.
    #[must_use]
    pub fn mails(&self, to: &str) -> Vec<AuthMail> {
        self.app
            .platform
            .test_mailbox()
            .unwrap_or_else(|| panic!("the app has no test_sink email transport"))
            .mails(to)
    }

    /// The fake Google issuer the app signs in against.
    #[must_use]
    pub const fn issuer(&self) -> &FakeIssuer {
        &self.issuer
    }

    /// The temp data dir.
    #[must_use]
    pub fn data_dir(&self) -> &Path {
        self.dir.path()
    }

    /// The test server, for requests the spec client can't send, such as a
    /// urlencoded form post.
    #[must_use]
    pub fn server(&self) -> &TestServer {
        &self.server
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
