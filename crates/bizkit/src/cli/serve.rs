//! The `serve` command.

use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Context as _;
use bizkit_core::{App, AppOptions};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use super::{Context, block_on};
use crate::modules::modules;

#[derive(Debug, Default, clap::Args)]
pub(crate) struct Args {
    /// Address to listen on [default: from the config file, then 127.0.0.1:8080]
    #[arg(long, env = "BIZKIT_LISTEN")]
    pub(crate) listen: Option<SocketAddr>,

    /// Where the database and other files live [default: from the config file, then ./data]
    #[arg(long, env = "BIZKIT_DATA_DIR")]
    pub(crate) data_dir: Option<PathBuf>,
}

/// Serves until ctrl-c or SIGTERM.
pub(crate) fn run(args: &Args, ctx: &Context, out: &mut impl Write) -> anyhow::Result<()> {
    block_on(async {
        let shutdown = CancellationToken::new();
        let signal = shutdown.clone();
        tokio::spawn(async move {
            wait_for_signal().await;
            tracing::info!("shutting down");
            signal.cancel();
        });
        let server = Server::start(args, ctx, startup_options()).await?;
        server.serve(out, shutdown).await
    })
}

/// The options the real server starts with. A `test-hooks` build reads
/// `BIZKIT_TEST_LOOPBACK_EGRESS=1` here, so the end-to-end suite can fetch
/// from a server on loopback. Release builds have no such switch.
fn startup_options() -> AppOptions {
    #[cfg(feature = "test-hooks")]
    {
        AppOptions {
            allow_loopback_egress: std::env::var("BIZKIT_TEST_LOOPBACK_EGRESS").as_deref()
                == Ok("1"),
            ..AppOptions::default()
        }
    }
    #[cfg(not(feature = "test-hooks"))]
    {
        AppOptions::default()
    }
}

async fn wait_for_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let Ok(mut term) = signal(SignalKind::terminate()) else {
            // Without a SIGTERM handler, ctrl-c still works.
            let _ignored = tokio::signal::ctrl_c().await;
            return;
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ignored = tokio::signal::ctrl_c().await;
    }
}

/// A built app and the socket it will serve on.
#[derive(Debug)]
pub(crate) struct Server {
    app: App,
    listener: TcpListener,
}

impl Server {
    /// Binds the listen address and builds the app. The flags win over the
    /// config file.
    pub(crate) async fn start(
        args: &Args,
        ctx: &Context,
        options: AppOptions,
    ) -> anyhow::Result<Self> {
        let mut config = ctx.config()?;
        if let Some(listen) = args.listen {
            config.listen = listen;
        }
        if let Some(data_dir) = &args.data_dir {
            config.data_dir.clone_from(data_dir);
        }
        let listener = TcpListener::bind(config.listen)
            .await
            .with_context(|| format!("binding {}", config.listen))?;
        let app = App::build(config, modules(), options).await?;
        Ok(Self { app, listener })
    }

    /// The address the server is bound to.
    pub(crate) fn addr(&self) -> anyhow::Result<SocketAddr> {
        self.listener.local_addr().context("reading the bound address")
    }

    /// Prints the bound address, then serves until `shutdown` fires and the
    /// in-flight requests finish.
    pub(crate) async fn serve(
        self,
        out: &mut impl Write,
        shutdown: CancellationToken,
    ) -> anyhow::Result<()> {
        let addr = self.addr()?;
        let App { router, platform } = self.app;
        // The web app answers only what no API, MCP or module route did.
        let router = router.fallback_service(bizkit_web::router());
        writeln!(out, "listening on http://{addr}")?;
        out.flush()?;
        let stopping = platform.clone();
        let worker = tokio::spawn({
            let worker = platform.worker();
            let stop = platform.shutdown_token();
            async move { worker.run(stop).await }
        });
        let served =
            axum::serve(self.listener, router.into_make_service_with_connect_info::<SocketAddr>())
                .with_graceful_shutdown(async move {
                    shutdown.cancelled().await;
                    stopping.begin_shutdown();
                })
                .await
                .context("serving HTTP");
        // A server that failed to serve still stops the worker, so the
        // database closes only after in-flight jobs finish or release.
        platform.begin_shutdown();
        if let Err(err) = worker.await {
            tracing::error!(error = %err, "the job worker stopped abnormally");
        }
        platform.drain_sign_in_work().await;
        platform.db().close().await;
        served
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::healthcheck::get;

    fn test_options() -> AppOptions {
        AppOptions {
            secrets_key: Some(bizkit_core::secrets::SecretKey::generate()),
            ..AppOptions::default()
        }
    }

    fn ephemeral_args(dir: &tempfile::TempDir) -> Args {
        Args {
            listen: Some("127.0.0.1:0".parse().unwrap()),
            data_dir: Some(dir.path().to_path_buf()),
        }
    }

    #[tokio::test]
    async fn serves_the_api_and_health_check_until_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        let server = Server::start(&ephemeral_args(&dir), &Context::default(), test_options())
            .await
            .unwrap();
        let addr = server.addr().unwrap();
        let shutdown = CancellationToken::new();
        let task = tokio::spawn({
            let shutdown = shutdown.clone();
            async move {
                let mut out = Vec::new();
                server.serve(&mut out, shutdown).await.map(|()| out)
            }
        });

        let health = get(&format!("http://{addr}"), "/healthz").await.unwrap();
        assert_eq!(health.status, 200, "healthz");
        let health_body: serde_json::Value = serde_json::from_str(&health.body).unwrap();
        assert_eq!(health_body["status"], "ok", "healthz status");
        assert_eq!(health_body["version"], bizkit_core::build_info::VERSION, "healthz version");
        let meta = get(&format!("http://{addr}"), "/api/v1/meta").await.unwrap();
        assert_eq!(meta.status, 200, "meta status");
        let body: serde_json::Value = serde_json::from_str(&meta.body).unwrap();
        assert_eq!(body["version"], bizkit_core::build_info::VERSION, "meta version");
        assert_eq!(
            body["modules"],
            serde_json::json!(["feeds", "forms", "scripts"]),
            "the compiled-in modules"
        );
        let missing = get(&format!("http://{addr}"), "/api/v1/nope").await.unwrap();
        assert_eq!(missing.status, 404, "unknown API path");
        let page = get(&format!("http://{addr}"), "/w/acme/p/site/forms").await.unwrap();
        assert_eq!(page.status, 200, "an app path");
        assert!(page.body.contains("<html"), "serves the web app");
        let absent = get(&format!("http://{addr}"), "/auth/nope").await.unwrap();
        assert_eq!(absent.status, 404, "unmatched /auth is not the app");

        shutdown.cancel();
        let out = task.await.unwrap().unwrap();
        insta::with_settings!({ filters => vec![(r"127\.0\.0\.1:\d+", "127.0.0.1:[port]")] }, {
            insta::assert_snapshot!(String::from_utf8(out).unwrap(), @"listening on http://127.0.0.1:[port]");
        });
    }

    #[tokio::test]
    async fn a_bound_address_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let first = Server::start(&ephemeral_args(&dir), &Context::default(), test_options())
            .await
            .unwrap();
        let taken =
            Args { listen: Some(first.addr().unwrap()), data_dir: Some(dir.path().to_path_buf()) };
        let err = Server::start(&taken, &Context::default(), test_options()).await.unwrap_err();
        assert!(format!("{err:#}").starts_with("binding 127.0.0.1:"), "{err:#}");
    }

    #[tokio::test]
    async fn the_config_file_sets_the_data_dir_and_flags_override_it() {
        let dir = tempfile::tempdir().unwrap();
        let from_file = dir.path().join("from-file");
        let config_path = dir.path().join("config.yaml");
        std::fs::write(
            &config_path,
            format!("listen: 127.0.0.1:0\ndata_dir: {}\n", from_file.display()),
        )
        .unwrap();
        let ctx = Context::new(Some(config_path));
        let _server = Server::start(&Args::default(), &ctx, test_options()).await.unwrap();
        assert!(from_file.join("bizkit.db").is_file(), "database in the configured dir");

        let flagged = dir.path().join("flagged");
        let args = Args { listen: None, data_dir: Some(flagged.clone()) };
        let _other = Server::start(&args, &ctx, test_options()).await.unwrap();
        assert!(flagged.join("bizkit.db").is_file(), "the flag wins");
    }
}
