//! The `auth` section: Google and email sign-in.

use std::collections::BTreeSet;

use lettre::message::Mailbox;
use serde::Deserialize;
use url::Url;

use super::{check_public_url_like, is_loopback};
use crate::auth::policies::compile_glob;

/// The `auth` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AuthConfig {
    /// Google sign-in. Without it and without `email`, nobody can sign in,
    /// and the sign-in route sends visitors to `/sign-in?error=unavailable`.
    pub google: Option<GoogleConfig>,
    /// Sign-in with a key sent by email. Works alone or next to `google`.
    pub email: Option<EmailConfig>,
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

/// Sign in with a one-time key sent by email.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmailConfig {
    /// The sender, such as `bizkit <signin@example.com>`.
    pub from: String,
    /// How mail leaves the server.
    pub transport: MailTransport,
    /// How long a key works, in minutes: 10 to 15. Default 15.
    #[serde(default = "default_key_ttl_minutes")]
    pub key_ttl_minutes: u32,
    /// Which emails may create an account. The first match wins. With none,
    /// only existing users can sign in by email.
    #[serde(default)]
    pub policies: Vec<PolicyConfig>,
}

const fn default_key_ttl_minutes() -> u32 {
    15
}

pub use self::transport::MailTransport;

// The derive generates an empty field enum for the field-less `TestSink {}`
// variant, which `clippy::empty_enums` flags outside the enum's own scope.
#[cfg_attr(
    feature = "test-hooks",
    expect(clippy::empty_enums, reason = "serde's generated code for `TestSink {}`")
)]
mod transport {
    use serde::Deserialize;

    use super::SmtpConfig;

    /// How sign-in mail leaves the server.
    #[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
    #[serde(rename_all = "snake_case", deny_unknown_fields)]
    pub enum MailTransport {
        /// An SMTP server.
        Smtp(SmtpConfig),
        /// Keeps mail in memory, readable at `/__test/mail/{address}`. Exists
        /// only in `test-hooks` builds, so a release build rejects it at
        /// parse time.
        #[cfg(feature = "test-hooks")]
        TestSink {},
    }
}

/// An SMTP server.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SmtpConfig {
    /// `smtps://user:@host:465`, or `smtp://` with `?tls=required` for
    /// STARTTLS. Plain `smtp://` works only on a loopback host. Percent-encode
    /// an `@` in the user name. The password comes from `password_env`.
    pub url: Url,
    /// The name of the environment variable that holds the SMTP password.
    /// Default `SMTP_PASSWORD`. Not read when the URL has no user name.
    #[serde(default = "default_password_env")]
    pub password_env: String,
}

fn default_password_env() -> String {
    "SMTP_PASSWORD".to_owned()
}

/// One email policy.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyConfig {
    /// Required and unique, for log messages.
    pub name: String,
    /// Case-insensitive globs on the normalized email. `*` matches any
    /// characters, including dots and `+`.
    pub matches: Vec<String>,
    /// Whether a matching new email may create an account. A matching
    /// existing user may sign in either way. Default true.
    #[serde(default = "default_true")]
    pub sign_up: bool,
}

const fn default_true() -> bool {
    true
}

pub(super) fn check(auth: &AuthConfig, public_url: Option<&Url>, errors: &mut Vec<String>) {
    if let Some(google) = &auth.google {
        check_google(google, public_url, errors);
    }
    if let Some(email) = &auth.email {
        check_email(email, public_url, errors);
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

fn check_email(email: &EmailConfig, public_url: Option<&Url>, errors: &mut Vec<String>) {
    if public_url.is_none() {
        errors.push("auth.email needs public_url, which builds the sign-in link".to_owned());
    }
    if email.from.parse::<Mailbox>().is_err() {
        errors.push(format!("auth.email.from {:?} is not a mailbox", email.from));
    }
    match &email.transport {
        MailTransport::Smtp(smtp) => check_smtp(smtp, errors),
        #[cfg(feature = "test-hooks")]
        MailTransport::TestSink {} => {}
    }
    if !(10..=15).contains(&email.key_ttl_minutes) {
        errors
            .push(format!("auth.email.key_ttl_minutes {} must be 10 to 15", email.key_ttl_minutes));
    }
    check_policies(&email.policies, errors);
}

fn check_smtp(smtp: &SmtpConfig, errors: &mut Vec<String>) {
    match smtp.url.scheme() {
        "smtps" => {}
        "smtp" => {
            let tls_required = smtp.url.query_pairs().any(|(k, v)| k == "tls" && v == "required");
            if !tls_required && !is_loopback(&smtp.url) {
                errors.push(
                    "auth.email.transport.smtp.url: plain smtp:// off loopback needs ?tls=required, or use smtps://"
                        .to_owned(),
                );
            }
        }
        other => errors
            .push(format!("auth.email.transport.smtp.url scheme {other} must be smtp or smtps")),
    }
    if smtp.password_env.trim().is_empty() {
        errors.push("auth.email.transport.smtp.password_env must not be empty".to_owned());
    }
}

fn check_policies(policies: &[PolicyConfig], errors: &mut Vec<String>) {
    let mut names = BTreeSet::new();
    for (i, policy) in policies.iter().enumerate() {
        let label = if policy.name.trim().is_empty() {
            errors.push(format!("auth.email.policies[{i}]: name is required"));
            format!("auth.email.policies[{i}]")
        } else {
            if !names.insert(policy.name.as_str()) {
                errors.push(format!("auth.email.policies: duplicate name {}", policy.name));
            }
            format!("policy {}", policy.name)
        };
        if policy.matches.is_empty() {
            errors.push(format!("{label}: matches must not be empty"));
        }
        for pattern in &policy.matches {
            if let Err(err) = compile_glob(pattern) {
                errors.push(format!("{label}: bad glob {pattern:?}: {err}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::MailTransport;
    use crate::config::Config;

    const GOOGLE: &str = "  google: {client_id: a, allowed_domains: [x.test]}\n";

    fn email_config(email_body: &str) -> String {
        format!("public_url: https://x.test\nauth:\n  email:\n{email_body}")
    }

    fn errors_of(yaml: &str) -> String {
        format!("{:#}", Config::from_yaml(yaml).unwrap_err())
    }

    const SMTPS: &str = "    from: 'bizkit <a@x.test>'\n    transport: {smtp: {url: 'smtps://u@mail.x.test:465'}}\n";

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
    fn email_defaults() {
        let config = Config::from_yaml(&email_config(SMTPS)).unwrap();
        let email = config.auth.email.unwrap();
        assert_eq!(email.key_ttl_minutes, 15, "ttl");
        assert!(email.policies.is_empty(), "no policies is allowed");
        match email.transport {
            MailTransport::Smtp(smtp) => {
                assert_eq!(smtp.password_env, "SMTP_PASSWORD", "password env");
            }
            #[cfg(feature = "test-hooks")]
            MailTransport::TestSink {} => panic!("expected smtp"),
        }
    }

    #[test]
    fn email_alone_google_alone_both_and_neither_are_valid() {
        assert!(Config::from_yaml(&email_config(SMTPS)).is_ok(), "email only");
        assert!(
            Config::from_yaml(&format!("public_url: https://x.test\nauth:\n{GOOGLE}")).is_ok(),
            "google only"
        );
        let both = format!("{}{GOOGLE}", email_config(SMTPS));
        assert!(Config::from_yaml(&both).is_ok(), "both: {both}");
        assert!(Config::from_yaml("auth: {}\n").is_ok(), "neither");
    }

    #[test]
    fn email_needs_public_url_and_a_mailbox() {
        let err = errors_of(
            "auth:\n  email:\n    from: nope\n    transport: {smtp: {url: 'smtps://u@m.x.test'}}\n",
        );
        insta::assert_snapshot!(err, @"invalid config: auth.email needs public_url, which builds the sign-in link; auth.email.from \"nope\" is not a mailbox");
    }

    #[test]
    fn smtp_scheme_rules() {
        let url = |u: &str| {
            email_config(&format!("    from: a@x.test\n    transport: {{smtp: {{url: '{u}'}}}}\n"))
        };
        for ok in [
            "smtps://u@m.x.test:465",
            "smtp://u@m.x.test:587?tls=required",
            "smtp://localhost:1025",
            "smtp://127.0.0.1:1025",
            "smtp://[::1]:1025",
        ] {
            assert!(Config::from_yaml(&url(ok)).is_ok(), "{ok}");
        }
        assert!(
            errors_of(&url("smtp://u@m.x.test:25")).contains("needs ?tls=required"),
            "plain smtp off loopback"
        );
        assert!(
            errors_of(&url("smtp://u@m.x.test:25?tls=opportunistic"))
                .contains("needs ?tls=required"),
            "other tls value"
        );
        assert!(errors_of(&url("http://m.x.test")).contains("must be smtp or smtps"), "scheme");
    }

    #[test]
    fn password_env_must_not_be_empty() {
        let yaml = email_config(
            "    from: a@x.test\n    transport: {smtp: {url: 'smtps://u@m.x.test', password_env: ' '}}\n",
        );
        assert!(errors_of(&yaml).contains("password_env must not be empty"), "empty env");
    }

    #[test]
    fn ttl_is_10_to_15() {
        for (minutes, ok) in [(9, false), (10, true), (15, true), (16, false)] {
            let yaml = email_config(&format!("{SMTPS}    key_ttl_minutes: {minutes}\n"));
            assert_eq!(Config::from_yaml(&yaml).is_ok(), ok, "{minutes} minutes");
        }
    }

    #[test]
    fn policy_rules() {
        let with = |policies: &str| email_config(&format!("{SMTPS}    policies: {policies}\n"));
        let ok = with(
            "[{name: team, matches: ['*@x.test']}, {name: other, matches: [a@y.test], sign_up: false}]",
        );
        let config = Config::from_yaml(&ok).unwrap();
        assert!(config.auth.email.unwrap().policies[0].sign_up, "sign_up defaults to true");

        assert!(
            errors_of(&with("[{name: a, matches: [x]}, {name: a, matches: [y]}]"))
                .contains("duplicate name a"),
            "duplicate"
        );
        assert!(
            errors_of(&with("[{name: ' ', matches: [x]}]")).contains("name is required"),
            "empty name"
        );
        assert!(
            errors_of(&with("[{name: a, matches: []}]"))
                .contains("policy a: matches must not be empty"),
            "no matches"
        );
        assert!(
            errors_of(&with("[{name: a, matches: ['[']}]")).contains("policy a: bad glob \"[\""),
            "bad glob"
        );
        assert!(
            Config::from_yaml(&with("[{name: a, matches: [x], join: []}]")).is_err(),
            "unknown key"
        );
    }

    #[test]
    fn transport_is_required_and_unknown_keys_fail() {
        assert!(
            Config::from_yaml(&email_config("    from: a@x.test\n")).is_err(),
            "missing transport"
        );
        assert!(
            Config::from_yaml(&email_config(&format!("{SMTPS}    extra: 1\n"))).is_err(),
            "unknown key"
        );
        assert!(
            Config::from_yaml(&email_config(
                "    from: a@x.test\n    transport: {smtp: {url: 'smtps://u@m.x.test', extra: 1}}\n"
            ))
            .is_err(),
            "unknown smtp key"
        );
    }

    #[cfg(feature = "test-hooks")]
    #[test]
    fn the_test_sink_transport_parses_with_test_hooks() {
        let yaml = email_config("    from: a@x.test\n    transport: {test_sink: {}}\n");
        assert!(Config::from_yaml(&yaml).is_ok(), "test_sink");
    }

    #[cfg(not(feature = "test-hooks"))]
    #[test]
    fn the_test_sink_transport_is_rejected_without_test_hooks() {
        let yaml = email_config("    from: a@x.test\n    transport: {test_sink: {}}\n");
        assert!(Config::from_yaml(&yaml).is_err(), "test_sink");
    }
}
