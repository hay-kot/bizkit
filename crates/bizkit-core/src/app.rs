//! The application: platform state, registration and the router.

mod pending;
mod router;

use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context as _, bail};
use http::HeaderMap;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use self::pending::PendingWork;
use crate::auth::cookie;
use crate::auth::{EmailAuth, Oidc, OidcHttp, ReqwestOidc};
use crate::config::Config;
use crate::db::{Db, Owned};
use crate::egress::{HttpClient, ReqwestHttp};
use crate::hooks::{HookFanOut, Hooks};
use crate::jobs::{Bus, Handlers, Worker};
use crate::limit::{Limits, Prefix, client_ip, limit_key};
use crate::module::{Module, Registration, register_all};
use crate::ops::{AccessLookup, Registry, SqlAccess};
use crate::secrets::{SecretKey, Secrets};
use crate::tenancy::ProjectSecrets;
use crate::time::{Clock, SystemClock, UnixMillis};

/// A compiled-in module, as the feature list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleInfo {
    /// The module name.
    pub name: &'static str,
    /// One line saying what the module provides.
    pub description: &'static str,
}

/// Email sign-in tasks that run at once.
const SIGN_IN_CONCURRENCY: usize = 4;

/// Email sign-in tasks that wait or run. Start drops new work past this.
const SIGN_IN_PENDING_LIMIT: usize = 100;

/// How long shutdown waits for email sign-in work.
const SIGN_IN_DRAIN: std::time::Duration = std::time::Duration::from_secs(10);

/// Shared platform state. Cheap to clone; operations and resolvers reach it
/// through [`crate::ops::OpCtx::platform`].
#[derive(Debug, Clone)]
pub struct Platform(Arc<PlatformInner>);

#[derive(Debug)]
struct PlatformInner {
    config: Config,
    db: Db,
    clock: Arc<dyn Clock>,
    http: Arc<dyn HttpClient>,
    registry: Arc<Registry>,
    access: Arc<dyn AccessLookup>,
    modules: Vec<ModuleInfo>,
    oidc: Option<Oidc>,
    email: Option<EmailAuth>,
    sign_in_work: TaskTracker,
    sign_in_permits: Arc<Semaphore>,
    sign_in_pending: PendingWork,
    trusted_proxies: Vec<Prefix>,
    limits: Limits,
    secrets: ProjectSecrets,
    bus: Bus,
    handlers: Arc<Handlers>,
    hooks: Arc<Hooks>,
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

    /// Outbound HTTP to user-supplied URLs. It reaches public addresses only.
    #[must_use]
    pub fn http(&self) -> &Arc<dyn HttpClient> {
        &self.0.http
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

    /// The rate limiters core applies to sign-in.
    #[must_use]
    pub fn limits(&self) -> &Limits {
        &self.0.limits
    }

    /// The key a per-client rate limit counts a request under, from the peer
    /// address and `X-Forwarded-For` as `trusted_proxies` allows. IPv6
    /// clients count by their /64.
    #[must_use]
    pub fn client_key(&self, peer: IpAddr, headers: &HeaderMap) -> String {
        let forwarded = headers.get_all("x-forwarded-for").iter().filter_map(|v| v.to_str().ok());
        limit_key(client_ip(peer, forwarded, &self.0.trusted_proxies))
    }

    /// True when the session cookie must be Secure for this request.
    #[must_use]
    pub fn cookie_secure(&self, headers: &HeaderMap) -> bool {
        cookie::is_secure(self.0.config.public_url.as_ref(), headers)
    }

    /// The project secrets, sealed with the instance key.
    #[must_use]
    pub fn secrets(&self) -> &ProjectSecrets {
        &self.0.secrets
    }

    /// Writes jobs and event deliveries into a write transaction, so they
    /// commit with the change that caused them.
    #[must_use]
    pub fn bus(&self) -> &Bus {
        &self.0.bus
    }

    /// The background job worker. [`Worker::run`] with
    /// [`Platform::shutdown_token`] is what the server runs;
    /// [`Worker::run_due`] runs due jobs once, for tests.
    #[must_use]
    pub fn worker(&self) -> Worker {
        Worker::new(self.clone(), Arc::clone(&self.0.handlers))
    }

    pub(crate) fn hooks(&self) -> &Hooks {
        &self.0.hooks
    }

    pub(crate) fn oidc(&self) -> Option<&Oidc> {
        self.0.oidc.as_ref()
    }

    pub(crate) fn email(&self) -> Option<&EmailAuth> {
        self.0.email.as_ref()
    }

    /// Runs email sign-in work off the request path. The tracker lets
    /// shutdown and tests wait for it, and the semaphore bounds how many
    /// run at once. Work is dropped, with a log line, once shutdown has
    /// closed the tracker or [`SIGN_IN_PENDING_LIMIT`] tasks are pending.
    pub(crate) fn spawn_sign_in_work(&self, work: impl Future<Output = ()> + Send + 'static) {
        if self.0.sign_in_work.is_closed() {
            tracing::info!("email sign-in work skipped: the platform is shutting down");
            return;
        }
        let Some(slot) = self.0.sign_in_pending.try_acquire(SIGN_IN_PENDING_LIMIT) else {
            tracing::warn!(limit = SIGN_IN_PENDING_LIMIT, "email sign-in work dropped: queue full");
            return;
        };
        let permits = Arc::clone(&self.0.sign_in_permits);
        self.0.sign_in_work.spawn(async move {
            let _slot = slot;
            if let Ok(_permit) = permits.acquire_owned().await {
                work.await;
            }
        });
    }

    /// Stops accepting email sign-in work and waits up to ten seconds for
    /// what runs. Call it at shutdown, before closing the database.
    pub async fn drain_sign_in_work(&self) {
        self.0.sign_in_work.close();
        if tokio::time::timeout(SIGN_IN_DRAIN, self.0.sign_in_work.wait()).await.is_err() {
            tracing::warn!("email sign-in work did not finish before shutdown");
        }
    }

    /// Waits for the email sign-in work started so far, then accepts more.
    /// Tests call it before they read the mailbox.
    #[cfg(feature = "test-hooks")]
    pub async fn sign_in_work_done(&self) {
        self.0.sign_in_work.close();
        self.0.sign_in_work.wait().await;
        self.0.sign_in_work.reopen();
    }

    /// The mailbox `auth.email.transport: test_sink` writes to.
    #[cfg(feature = "test-hooks")]
    #[must_use]
    pub fn test_mailbox(&self) -> Option<&crate::mail::TestMailbox> {
        self.0.email.as_ref().and_then(|email| email.mailbox.as_ref())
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
    /// The instance secrets key. `None` reads the environment variable
    /// `secrets_key_env` names.
    pub secrets_key: Option<SecretKey>,
    /// The Google OAuth client secret. `None` reads the environment variable
    /// `auth.google.client_secret_env` names.
    pub google_client_secret: Option<String>,
    /// How the `OpenID Connect` flow reaches the provider. `None` makes real
    /// HTTP requests.
    pub oidc_http: Option<Arc<dyn OidcHttp>>,
    /// The client for outbound HTTP to user-supplied URLs. `None` makes the
    /// public-only client.
    pub http: Option<Arc<dyn HttpClient>>,
    /// Lets the default outbound client reach loopback addresses, for
    /// end-to-end tests. Ignored when `http` is set.
    #[cfg(feature = "test-hooks")]
    pub allow_loopback_egress: bool,
    /// The fake issuer to serve at `<public_url>/__test/oidc` when
    /// `auth.google.issuer` names that address. `None` makes a fresh one.
    #[cfg(feature = "test-hooks")]
    pub fake_issuer: Option<crate::auth::fake_issuer::FakeIssuer>,
}

impl Default for AppOptions {
    fn default() -> Self {
        Self {
            clock: Arc::new(SystemClock),
            access: None,
            secrets_key: None,
            google_client_secret: None,
            oidc_http: None,
            http: None,
            #[cfg(feature = "test-hooks")]
            allow_loopback_egress: false,
            #[cfg(feature = "test-hooks")]
            fake_issuer: None,
        }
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
        mut options: AppOptions,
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
        let secrets = build_secrets(&config, &mut options, &db)?;
        let oidc = build_oidc(&config, &options)?;
        let http = build_http(&options)?;
        let email = EmailAuth::build(&config)?;
        let extra = extra_public(&config, &mut options, email.as_ref());
        let trusted_proxies = config
            .trusted_proxies
            .iter()
            .map(|entry| Prefix::parse(entry))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| anyhow::anyhow!("trusted_proxies: {err}"))?;

        let Registration { registry, routes, public, mut handlers, hooks, .. } = registration;
        let hooks = Arc::new(hooks.finish());
        if hooks.has_async_points() {
            handlers.fan_outs.push(Arc::new(HookFanOut::new(Arc::clone(&hooks))));
        }
        let handlers = Arc::new(handlers);
        let bus = Bus::new(Arc::clone(&handlers), Arc::clone(&options.clock));
        let infos = modules
            .iter()
            .map(|module| ModuleInfo { name: module.name(), description: module.describe() })
            .collect();
        let access = options.access.unwrap_or_else(|| Arc::new(SqlAccess::new(db.clone())));
        let platform = Platform(Arc::new(PlatformInner {
            config,
            db,
            clock: options.clock,
            http,
            registry: Arc::new(registry),
            access,
            modules: infos,
            oidc,
            email,
            sign_in_work: TaskTracker::new(),
            sign_in_permits: Arc::new(Semaphore::new(SIGN_IN_CONCURRENCY)),
            sign_in_pending: PendingWork::default(),
            trusted_proxies,
            limits: Limits::default(),
            secrets,
            bus,
            handlers,
            hooks,
            shutdown: CancellationToken::new(),
        }));
        platform.worker().register_periodic().await.context("registering periodic handlers")?;
        for module in &modules {
            module
                .startup(&platform)
                .await
                .with_context(|| format!("starting module {}", module.name()))?;
        }
        #[cfg(feature = "test-hooks")]
        let extra = extra.merge(crate::hooks::test_point::router(platform.clone()));
        let router = router::build(&platform, &routes, &public, extra);
        Ok(Self { router, platform })
    }
}

/// The sealing key: the option, else the environment variable the config
/// names. Serving needs one; commands that never build an app don't.
fn build_secrets(
    config: &Config,
    options: &mut AppOptions,
    db: &Db,
) -> anyhow::Result<ProjectSecrets> {
    let key = if let Some(key) = options.secrets_key.take() {
        key
    } else {
        let text = std::env::var(&config.secrets_key_env).with_context(|| {
            format!(
                "the secrets key is not set: put 32 random bytes in base64 in {} \
                 (generate with `openssl rand -base64 32`)",
                config.secrets_key_env
            )
        })?;
        SecretKey::from_base64(&text)
            .with_context(|| format!("reading the secrets key from {}", config.secrets_key_env))?
    };
    Ok(ProjectSecrets::new(db.clone(), Secrets::new(&key)))
}

/// Google as a relying party, when `auth.google` is configured.
fn build_oidc(config: &Config, options: &AppOptions) -> anyhow::Result<Option<Oidc>> {
    let (Some(google), Some(public_url)) = (&config.auth.google, &config.public_url) else {
        return Ok(None);
    };
    let secret = match &options.google_client_secret {
        Some(secret) => secret.clone(),
        None => std::env::var(&google.client_secret_env).with_context(|| {
            format!(
                "auth.google needs the client secret in the environment variable {}",
                google.client_secret_env
            )
        })?,
    };
    let http: Arc<dyn OidcHttp> = match &options.oidc_http {
        Some(http) => Arc::clone(http),
        None => Arc::new(ReqwestOidc::new().context("building the HTTP client for sign-in")?),
    };
    let redirect = public_url.join("/auth/google/callback").context("building the redirect URI")?;
    Oidc::new(google, secret, &redirect, http).map(Some)
}

/// The option, else the public-only client.
fn build_http(options: &AppOptions) -> anyhow::Result<Arc<dyn HttpClient>> {
    if let Some(http) = &options.http {
        return Ok(Arc::clone(http));
    }
    #[cfg(feature = "test-hooks")]
    if options.allow_loopback_egress {
        return Ok(Arc::new(ReqwestHttp::allowing_loopback()?));
    }
    Ok(Arc::new(ReqwestHttp::new()?))
}

/// Routes that sit outside authentication and the CSRF guard.
#[cfg(feature = "test-hooks")]
fn extra_public(
    config: &Config,
    options: &mut AppOptions,
    email: Option<&EmailAuth>,
) -> axum::Router {
    let mail = email
        .and_then(|email| email.mailbox.as_ref())
        .map_or_else(axum::Router::new, crate::mail::TestMailbox::router);
    crate::auth::fake_issuer::mount(config, options.fake_issuer.take())
        .merge(crate::test_sink::router())
        .merge(mail)
}

/// Routes that sit outside authentication and the CSRF guard.
#[cfg(not(feature = "test-hooks"))]
fn extra_public(
    _config: &Config,
    _options: &mut AppOptions,
    _email: Option<&EmailAuth>,
) -> axum::Router {
    axum::Router::new()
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
