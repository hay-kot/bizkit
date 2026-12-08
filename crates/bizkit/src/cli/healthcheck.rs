//! The `healthcheck` command, for container health checks: a plain HTTP/1.1
//! request to `/healthz`, so the image needs no `curl`.

use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use anyhow::{Context as _, bail};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;
use url::Url;

use super::{Context, block_on};

const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, clap::Args)]
pub(crate) struct Args {
    /// Base URL of the server [default: the listen address in the config file]
    #[arg(long, env = "BIZKIT_HEALTHCHECK_URL")]
    pub(crate) url: Option<String>,
}

/// What a plain GET got back.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Reply {
    pub(crate) status: u16,
    pub(crate) body: String,
}

/// Checks `/healthz` and writes `ok` when the server answers 200.
pub(crate) fn run(args: &Args, ctx: &Context, out: &mut impl Write) -> anyhow::Result<()> {
    let base = match &args.url {
        Some(url) => url.clone(),
        None => local_url(ctx.config()?.listen),
    };
    let reply = block_on(get(&base, "/healthz"))?;
    if reply.status != 200 {
        bail!("{base} answered {} to /healthz", reply.status);
    }
    writeln!(out, "ok")?;
    Ok(())
}

/// The URL to reach a server that listens on `listen`. A server bound to
/// every interface still answers on loopback.
fn local_url(listen: SocketAddr) -> String {
    let ip = match listen.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip @ (IpAddr::V4(_) | IpAddr::V6(_)) => ip,
    };
    format!("http://{}", SocketAddr::new(ip, listen.port()))
}

/// Sends `GET path` to the server at `base` (an `http://host:port` URL) and
/// reads the whole reply.
pub(crate) async fn get(base: &str, path: &str) -> anyhow::Result<Reply> {
    let url = Url::parse(base).with_context(|| format!("parsing {base}"))?;
    if url.scheme() != "http" {
        bail!("{base} must be an http:// URL");
    }
    let host = url.host_str().with_context(|| format!("{base} has no host"))?;
    let port = url.port_or_known_default().unwrap_or(80);
    let authority = format!("{host}:{port}");
    tokio::time::timeout(TIMEOUT, exchange(&authority, path))
        .await
        .with_context(|| format!("{authority} did not answer within {TIMEOUT:?}"))?
        .with_context(|| format!("asking {authority}"))
}

async fn exchange(authority: &str, path: &str) -> anyhow::Result<Reply> {
    let mut stream = TcpStream::connect(authority).await.context("connecting")?;
    let request = format!("GET {path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.context("sending the request")?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.context("reading the reply")?;
    parse_reply(&raw)
}

fn parse_reply(raw: &[u8]) -> anyhow::Result<Reply> {
    let text = String::from_utf8_lossy(raw);
    let (head, body) = text.split_once("\r\n\r\n").context("the reply has no header end")?;
    let status_line = head.lines().next().context("the reply is empty")?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .with_context(|| format!("bad status line {status_line:?}"))?;
    Ok(Reply { status, body: body.trim().to_owned() })
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;
    use std::net::TcpListener;

    use super::*;

    /// A one-shot server that answers `reply` to the first connection.
    fn canned(reply: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0_u8; 512];
            let _read = stream.read(&mut buffer).unwrap();
            stream.write_all(reply.as_bytes()).unwrap();
        });
        format!("http://{addr}")
    }

    fn check(base: &str) -> anyhow::Result<Vec<u8>> {
        let args = Args { url: Some(base.to_owned()) };
        let mut out = Vec::new();
        run(&args, &Context::default(), &mut out)?;
        Ok(out)
    }

    #[test]
    fn a_healthy_server_prints_ok() {
        let base = canned("HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok");
        assert_eq!(check(&base).unwrap(), b"ok\n", "output");
    }

    #[test]
    fn an_unhealthy_status_fails() {
        let base = canned("HTTP/1.1 503 Service Unavailable\r\n\r\n");
        let err = check(&base).unwrap_err();
        assert!(err.to_string().ends_with("answered 503 to /healthz"), "{err}");
    }

    #[test]
    fn nothing_listening_fails() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert!(check(&format!("http://127.0.0.1:{port}")).is_err(), "connection refused");
    }

    #[test]
    fn a_garbled_reply_fails() {
        let base = canned("not http");
        assert!(check(&base).is_err(), "no header end");
    }

    #[test]
    fn only_http_urls_work() {
        let err = check("https://127.0.0.1:1").unwrap_err();
        assert!(err.to_string().contains("must be an http:// URL"), "{err}");
    }

    #[test]
    fn the_default_url_uses_loopback_for_wildcard_addresses() {
        let url = |addr: &str| local_url(addr.parse().unwrap());
        assert_eq!(url("0.0.0.0:8080"), "http://127.0.0.1:8080", "v4 wildcard");
        assert_eq!(url("[::]:8080"), "http://[::1]:8080", "v6 wildcard");
        assert_eq!(url("10.1.2.3:9"), "http://10.1.2.3:9", "a specific address stays");
    }

    #[test]
    fn replies_parse_into_status_and_body() {
        let reply = parse_reply(b"HTTP/1.1 404 Not Found\r\nx: y\r\n\r\n{\"a\":1}\n").unwrap();
        assert_eq!(reply, Reply { status: 404, body: "{\"a\":1}".to_owned() }, "parsed");
    }

    #[test]
    fn the_default_url_follows_the_config_listen_address() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(&path, "listen: 127.0.0.1:1\n").unwrap();
        let err = run(&Args { url: None }, &Context::new(Some(path)), &mut Vec::new()).unwrap_err();
        assert!(
            format!("{err:#}").contains("127.0.0.1:1"),
            "the check hit the configured port: {err:#}"
        );
    }
}
