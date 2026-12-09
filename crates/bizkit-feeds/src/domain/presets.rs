//! Providers with a known signature scheme, as full verifier configs.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::EventIdSource;
use super::verifier::{Expanded, Verifier};
use super::verify::{
    Algorithm, Ed25519, Ed25519Format, HmacBody, HmacTemplate, Prehash, SecretEncoding,
    SignatureEncoding, SignatureFormat, SignatureHeader, StaticToken, TimestampSource,
};

/// A provider with a known signature scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Preset {
    /// GitHub: `X-Hub-Signature-256`, deduplicated by `X-GitHub-Delivery`.
    Github,
    /// Shopify: `X-Shopify-Hmac-Sha256` in base64.
    Shopify,
    /// Linear: `Linear-Signature`.
    Linear,
    /// Sentry integrations: `Sentry-Hook-Signature`.
    Sentry,
    /// Stripe: `Stripe-Signature` (`t=..,v1=..`), 300 s tolerance.
    Stripe,
    /// Slack: `X-Slack-Signature` over `v0:{timestamp}:{body}`.
    Slack,
    /// Standard Webhooks and Svix: `webhook-*` headers, `whsec_` secrets.
    StandardWebhooks,
    /// GitLab's legacy secret token in `X-Gitlab-Token`.
    GitlabToken,
    /// GitLab 19.0+ signing tokens, which follow Standard Webhooks.
    GitlabSigning,
    /// Discord interactions: Ed25519 over timestamp and body. The secret
    /// holds the application's public key.
    Discord,
}

fn header(name: &str) -> String {
    name.to_owned()
}

fn hmac_body(
    name: &str,
    encoding: SignatureEncoding,
    prefix: &str,
    secrets: Vec<String>,
    preset: Preset,
) -> Verifier {
    Verifier::HmacBody(HmacBody {
        header: header(name),
        algorithm: Algorithm::Sha256,
        encoding,
        prefix: prefix.to_owned(),
        secrets,
        preset: Some(preset),
    })
}

fn standard_webhooks(secrets: Vec<String>, preset: Preset) -> Verifier {
    Verifier::HmacTemplate(HmacTemplate {
        algorithm: Algorithm::Sha256,
        encoding: SignatureEncoding::Base64,
        template: "{id}.{timestamp}.{body}".to_owned(),
        signature: SignatureHeader {
            header: header("webhook-signature"),
            format: SignatureFormat::StandardWebhooks,
            prefix: String::new(),
        },
        timestamp: TimestampSource::Header(header("webhook-timestamp")),
        id_header: Some(header("webhook-id")),
        tolerance_secs: Some(300),
        secret_encoding: SecretEncoding::Whsec,
        secrets,
        preset: Some(preset),
    })
}

/// A request a provider sends to check the endpoint, and the answer it
/// expects. A verified request that matches is answered and not stored.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Handshake {
    /// Where in the JSON body the marker is.
    pointer: &'static str,
    /// The value the marker has in a handshake.
    marker: i64,
    /// The JSON body of the answer.
    reply: &'static str,
}

impl Handshake {
    /// The answer, if `body` is this handshake.
    pub(crate) fn answer(&self, body: &[u8]) -> Option<serde_json::Value> {
        let json: serde_json::Value = serde_json::from_slice(body).ok()?;
        (json.pointer(self.pointer)?.as_i64()? == self.marker)
            .then(|| serde_json::from_str(self.reply).ok())
            .flatten()
    }
}

impl Preset {
    /// The provider's endpoint check, if it has one. Discord sends a PING
    /// (`{"type":1}`) and wants `{"type":1}` back.
    pub(crate) const fn handshake(self) -> Option<Handshake> {
        match self {
            Self::Discord => {
                Some(Handshake { pointer: "/type", marker: 1, reply: r#"{"type":1}"# })
            }
            Self::Github
            | Self::Shopify
            | Self::Linear
            | Self::Sentry
            | Self::Stripe
            | Self::Slack
            | Self::StandardWebhooks
            | Self::GitlabToken
            | Self::GitlabSigning => None,
        }
    }

    /// The full config this preset stands for, with `secrets` as the key
    /// names, and where the provider puts its event ID.
    pub(crate) fn expand(self, secrets: Vec<String>) -> Expanded {
        Expanded { verifier: self.verifier(secrets), event_id_from: self.event_id_from() }
    }

    fn event_id_from(self) -> Option<EventIdSource> {
        let header = |name: &str| Some(EventIdSource::Header(name.to_owned()));
        let pointer = |path: &str| Some(EventIdSource::Pointer(path.to_owned()));
        match self {
            Self::Github => header("X-GitHub-Delivery"),
            Self::Shopify => header("X-Shopify-Webhook-Id"),
            Self::Linear => header("Linear-Delivery"),
            Self::Sentry => header("Request-ID"),
            Self::Stripe => pointer("/id"),
            Self::Slack => pointer("/event_id"),
            Self::StandardWebhooks | Self::GitlabSigning => header("webhook-id"),
            Self::GitlabToken => header("X-Gitlab-Event-UUID"),
            Self::Discord => None,
        }
    }

    fn verifier(self, secrets: Vec<String>) -> Verifier {
        use SignatureEncoding::{Base64, Hex};
        match self {
            Self::Github => hmac_body("X-Hub-Signature-256", Hex, "sha256=", secrets, self),
            Self::Shopify => hmac_body("X-Shopify-Hmac-Sha256", Base64, "", secrets, self),
            Self::Linear => hmac_body("Linear-Signature", Hex, "", secrets, self),
            Self::Sentry => hmac_body("Sentry-Hook-Signature", Hex, "", secrets, self),
            Self::Stripe => Verifier::HmacTemplate(HmacTemplate {
                algorithm: Algorithm::Sha256,
                encoding: Hex,
                template: "{timestamp}.{body}".to_owned(),
                signature: SignatureHeader {
                    header: header("Stripe-Signature"),
                    format: SignatureFormat::Stripe,
                    prefix: String::new(),
                },
                timestamp: TimestampSource::Signature,
                id_header: None,
                tolerance_secs: Some(300),
                secret_encoding: SecretEncoding::Raw,
                secrets,
                preset: Some(self),
            }),
            Self::Slack => Verifier::HmacTemplate(HmacTemplate {
                algorithm: Algorithm::Sha256,
                encoding: Hex,
                template: "v0:{timestamp}:{body}".to_owned(),
                signature: SignatureHeader {
                    header: header("X-Slack-Signature"),
                    format: SignatureFormat::Prefixed,
                    prefix: "v0=".to_owned(),
                },
                timestamp: TimestampSource::Header(header("X-Slack-Request-Timestamp")),
                id_header: None,
                tolerance_secs: Some(300),
                secret_encoding: SecretEncoding::Raw,
                secrets,
                preset: Some(self),
            }),
            Self::StandardWebhooks | Self::GitlabSigning => standard_webhooks(secrets, self),
            Self::GitlabToken => Verifier::StaticToken(StaticToken {
                header: header("X-Gitlab-Token"),
                secrets,
                preset: Some(self),
            }),
            Self::Discord => Verifier::Ed25519(Ed25519 {
                signature_header: header("X-Signature-Ed25519"),
                timestamp_header: header("X-Signature-Timestamp"),
                template: "{timestamp}{body}".to_owned(),
                endpoint_id: None,
                id_header: None,
                encoding: Hex,
                format: Ed25519Format::Plain,
                prehash: Prehash::None,
                tolerance_secs: None,
                public_keys: secrets,
                preset: Some(self),
            }),
        }
    }
}
