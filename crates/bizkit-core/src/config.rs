//! The config file: one YAML document, read once at startup.

use std::collections::BTreeMap;
use std::fmt;
use std::io::ErrorKind;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use serde::Deserialize;
use url::{Host, Url};

use crate::limit::Prefix;

/// Server settings. Command-line flags override `listen` and `data_dir`
/// before [`crate::App::build`] sees them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// The address to listen on. Default `127.0.0.1:8080`.
    pub listen: SocketAddr,
    /// The URL users reach the server at, for links and the CSRF origin
    /// check. Without it, links use the address the server bound.
    pub public_url: Option<Url>,
    /// Where the database and other files live. Default `./data`.
    pub data_dir: PathBuf,
    /// Networks whose `X-Forwarded-For` header is trusted, as CIDR strings
    /// such as `10.0.0.0/8`, or bare addresses.
    pub trusted_proxies: Vec<String>,
    /// The name of the environment variable that holds the instance secrets
    /// key: 32 random bytes in standard base64. Serving fails without it.
    pub secrets_key_env: String,
    /// Sign-in settings.
    pub auth: AuthConfig,
    /// Each module's own section, keyed by module name. A module parses its
    /// section itself, so unknown keys inside it are the module's to reject.
    pub modules: BTreeMap<String, serde_json::Value>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            listen: SocketAddr::from(([127, 0, 0, 1], 8080)),
            public_url: None,
            data_dir: PathBuf::from("./data"),
            trusted_proxies: Vec::new(),
            secrets_key_env: "BIZKIT_SECRETS_KEY".to_owned(),
            auth: AuthConfig::default(),
            modules: BTreeMap::new(),
        }
    }
}

/// The `auth` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AuthConfig {
    /// Google sign-in. Without it nobody can sign in, and the sign-in route
    /// sends visitors to `/sign-in?error=unavailable`.
    pub google: Option<GoogleConfig>,
}

/// Sign in with Google (`OpenID Connect`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoogleConfig {
    /// The OAuth client ID.
    pub client_id: String,
    /// The name of the environment variable that holds the OAuth client
    /// secret. Default `GOOGLE_CLIENT_SECRET`.
    #[serde(default = "default_client_secret_env")]
    pub client_secret_env: String,
    /// Workspace domains that may sign in, matched against the `hd` claim
    /// without regard to case. Must not be empty.
    pub allowed_domains: Vec<String>,
    /// The `OpenID Connect` issuer, compared as text with the `issuer` of its
    /// discovery document, so no trailing slash is added. Default
    /// `https://accounts.google.com`. Tests and the dev stack point it at
    /// the fake issuer a `test-hooks` build serves at
    /// `<public_url>/__test/oidc`.
    #[serde(default = "default_issuer")]
    pub issuer: String,
}

fn default_client_secret_env() -> String {
    "GOOGLE_CLIENT_SECRET".to_owned()
}

fn default_issuer() -> String {
    "https://accounts.google.com".to_owned()
}

impl GoogleConfig {
    /// The allowed domains, lowercased.
    #[must_use]
    pub fn domains(&self) -> Vec<String> {
        self.allowed_domains.iter().map(|domain| domain.trim().to_lowercase()).collect()
    }
}

/// Every problem [`Config::validate`] found.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub struct ConfigErrors(pub Vec<String>);

impl fmt::Display for ConfigErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid config: {}", self.0.join("; "))
    }
}

impl Config {
    /// Parses a YAML document and validates it. An empty document gives the
    /// defaults, so `/dev/null` works as a config file.
    ///
    /// # Errors
    ///
    /// When the YAML doesn't parse, names an unknown key, or fails [`Config::validate`].
    pub fn from_yaml(text: &str) -> anyhow::Result<Self> {
        let config: Self = if text.trim().is_empty() {
            Self::default()
        } else {
            serde_saphyr::from_str(text).context("parsing the config")?
        };
        config.validate()?;
        Ok(config)
    }

    /// Reads the config file at `path`. A file that doesn't exist gives the
    /// defaults.
    ///
    /// # Errors
    ///
    /// When the file exists but can't be read, or its content is invalid.
    pub fn read(path: &Path) -> anyhow::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                Self::from_yaml(&text).with_context(|| format!("config {}", path.display()))
            }
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err).with_context(|| format!("reading config {}", path.display())),
        }
    }

    /// Checks the whole config and reports every problem at once.
    ///
    /// # Errors
    ///
    /// Every problem found.
    pub fn validate(&self) -> Result<(), ConfigErrors> {
        let mut errors = Vec::new();
        if let Some(public_url) = &self.public_url {
            check_public_url(public_url, &mut errors);
        }
        for entry in &self.trusted_proxies {
            if let Err(reason) = Prefix::parse(entry) {
                errors.push(format!("trusted_proxies entry {entry:?}: {reason}"));
            }
        }
        if self.secrets_key_env.trim().is_empty() {
            errors.push("secrets_key_env must not be empty".to_owned());
        }
        if let Some(google) = &self.auth.google {
            check_google(google, self.public_url.as_ref(), &mut errors);
        }
        if errors.is_empty() { Ok(()) } else { Err(ConfigErrors(errors)) }
    }
}

fn check_google(google: &GoogleConfig, public_url: Option<&Url>, errors: &mut Vec<String>) {
    if public_url.is_none() {
        errors.push("auth.google needs public_url, which builds the redirect URI".to_owned());
    }
    if google.client_id.trim().is_empty() {
        errors.push("auth.google.client_id must not be empty".to_owned());
    }
    if google.client_secret_env.trim().is_empty() {
        errors.push("auth.google.client_secret_env must not be empty".to_owned());
    }
    if google.allowed_domains.is_empty() {
        errors.push("auth.google.allowed_domains must name at least one domain".to_owned());
    }
    for domain in &google.allowed_domains {
        let domain = domain.trim();
        if domain.is_empty() || domain.contains(['@', '/', ' ', '*']) {
            errors.push(format!("auth.google.allowed_domains entry {domain:?} is not a domain"));
        }
    }
    match Url::parse(&google.issuer) {
        Ok(issuer) => check_public_url_like(&issuer, "auth.google.issuer", errors),
        Err(_) => errors.push("auth.google.issuer is not a URL".to_owned()),
    }
}

fn check_public_url(url: &Url, errors: &mut Vec<String>) {
    check_public_url_like(url, "public_url", errors);
}

fn check_public_url_like(url: &Url, name: &str, errors: &mut Vec<String>) {
    match url.scheme() {
        "https" => {}
        "http" if is_loopback(url) => {}
        "http" => {
            errors.push(format!("{name} {url} must use https unless the host is loopback"));
        }
        other => errors.push(format!("{name} scheme {other} must be http or https")),
    }
}

fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(domain)) => domain == "localhost",
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_document_gives_the_defaults() {
        let config = Config::from_yaml("").unwrap();
        assert_eq!(config, Config::default(), "defaults");
        assert_eq!(config.listen.to_string(), "127.0.0.1:8080", "listen");
        assert_eq!(config.data_dir, PathBuf::from("./data"), "data_dir");
        assert_eq!(config.secrets_key_env, "BIZKIT_SECRETS_KEY", "secrets_key_env");
    }

    #[test]
    fn reads_every_key() {
        let config = Config::from_yaml(
            "listen: 0.0.0.0:9000\n\
             public_url: https://bizkit.example.com\n\
             data_dir: /var/lib/bizkit\n\
             trusted_proxies: [10.0.0.0/8, 2001:db8::/32, 192.0.2.1]\n\
             secrets_key_env: MY_KEY\n\
             modules:\n  forms:\n    max_fields: 12\n    nested: {a: [1, 2], b: true}\n",
        )
        .unwrap();
        assert_eq!(config.listen.port(), 9000, "listen");
        assert_eq!(config.trusted_proxies.len(), 3, "proxies");
        assert_eq!(
            config.modules["forms"],
            serde_json::json!({"max_fields": 12, "nested": {"a": [1, 2], "b": true}}),
            "module section as JSON"
        );
    }

    #[test]
    fn rejects_unknown_keys() {
        assert!(Config::from_yaml("not_a_setting: true\n").is_err(), "unknown key");
    }

    #[test]
    fn reports_every_problem_at_once() {
        let err = Config::from_yaml(
            "public_url: http://example.com\ntrusted_proxies: [nope, 10.0.0.0/40]\nsecrets_key_env: ''\n",
        )
        .unwrap_err();
        insta::assert_snapshot!(format!("{err:#}"), @"invalid config: public_url http://example.com/ must use https unless the host is loopback; trusted_proxies entry \"nope\": not an IP address; trusted_proxies entry \"10.0.0.0/40\": the prefix length must be a number from 0 to 32; secrets_key_env must not be empty");
    }

    #[test]
    fn plain_http_is_fine_on_loopback() {
        assert!(Config::from_yaml("public_url: http://localhost:5173\n").is_ok(), "localhost");
        assert!(Config::from_yaml("public_url: http://127.0.0.1:8080\n").is_ok(), "loopback ip");
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config::read(&dir.path().join("missing.yaml")).unwrap();
        assert_eq!(config, Config::default(), "missing file");
    }

    #[test]
    fn dev_null_gives_the_defaults() {
        assert_eq!(Config::read(Path::new("/dev/null")).unwrap(), Config::default(), "/dev/null");
    }

    #[test]
    fn a_file_is_read_and_named_in_errors() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(&path, "listen: 127.0.0.1:1\n").unwrap();
        assert_eq!(Config::read(&path).unwrap().listen.port(), 1, "read");
        std::fs::write(&path, "bogus: 1\n").unwrap();
        let err = format!("{:#}", Config::read(&path).unwrap_err());
        assert!(err.contains("config.yaml"), "the path is in the error: {err}");
    }

    #[test]
    fn google_defaults_and_validation() {
        let config = Config::from_yaml(
            "public_url: https://bizkit.example.com\nauth:\n  google:\n    client_id: abc\n    allowed_domains: [Example.com]\n",
        )
        .unwrap();
        let google = config.auth.google.as_ref().unwrap();
        assert_eq!(google.client_secret_env, "GOOGLE_CLIENT_SECRET", "secret env");
        assert_eq!(google.issuer, "https://accounts.google.com", "no trailing slash");
        assert_eq!(google.domains(), ["example.com"], "lowercased");

        let err =
            Config::from_yaml("auth:\n  google:\n    client_id: ''\n    allowed_domains: []\n")
                .unwrap_err();
        insta::assert_snapshot!(format!("{err:#}"), @"invalid config: auth.google needs public_url, which builds the redirect URI; auth.google.client_id must not be empty; auth.google.allowed_domains must name at least one domain");
        assert!(
            Config::from_yaml(
                "public_url: https://x.test\nauth: {google: {client_id: a, allowed_domains: [x.test], extra: 1}}\n"
            )
            .is_err(),
            "unknown key"
        );
        let plain = Config::from_yaml(
            "public_url: https://x.test\nauth: {google: {client_id: a, allowed_domains: [x.test], issuer: 'http://idp.example.com'}}\n",
        )
        .unwrap_err();
        assert!(
            format!("{plain:#}").contains("auth.google.issuer"),
            "plain http issuer: {plain:#}"
        );
    }

    #[test]
    fn the_checked_in_example_configs_load() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for name in ["dev/bizkit.yaml", "config.example.yaml"] {
            let config = Config::read(&root.join(name)).unwrap();
            assert!(config.auth.google.is_some(), "{name} sets up Google sign-in");
            assert!(config.public_url.is_some(), "{name} sets public_url");
        }
    }
}
