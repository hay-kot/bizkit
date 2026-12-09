//! How a feed checks that a delivery comes from its sender.

use bizkit_core::validate::FieldErrors;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::EventIdSource;

/// The most secrets a verifier lists. Rotation needs two; the rest is slack.
const MAX_SECRETS: usize = 10;

/// The longest signature prefix, such as `sha256=`.
const MAX_PREFIX_CHARS: usize = 32;

/// The signature algorithm of an HMAC verifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Algorithm {
    /// HMAC-SHA256.
    Sha256,
}

/// How the signature header spells the signature bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SignatureEncoding {
    /// Lowercase or uppercase hex.
    Hex,
    /// Standard base64 with padding.
    Base64,
}

/// A signature over the raw body, such as GitHub's `X-Hub-Signature-256`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct HmacBody {
    /// The header that carries the signature.
    pub header: String,
    /// The algorithm. Only `sha256` for now.
    pub algorithm: Algorithm,
    /// How the header spells the signature.
    pub encoding: SignatureEncoding,
    /// Text the header value starts with before the signature, such as
    /// `sha256=`. Empty when left out.
    #[serde(default)]
    pub prefix: String,
    /// Names of project secrets that may hold the key. A delivery passes when
    /// any of them matches, so rotation is: add the new name, later remove
    /// the old one.
    pub secrets: Vec<String>,
    /// The preset this config came from, kept as a label. Changing a preset
    /// later never changes a stored feed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<Preset>,
}

/// How a feed verifies deliveries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Verifier {
    /// Trust every delivery. The key in the ingest URL is the only gate.
    None,
    /// An HMAC of the raw body in a header.
    HmacBody(HmacBody),
}

/// A provider with a known signature scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Preset {
    /// GitHub webhooks: `X-Hub-Signature-256`, deduplicated by
    /// `X-GitHub-Delivery`.
    Github,
}

/// A preset and the secrets that hold its key.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PresetInput {
    /// The provider.
    pub preset: Preset,
    /// Names of project secrets that may hold the key.
    pub secrets: Vec<String>,
}

/// What a request may say about a verifier: a preset with its secrets, or a
/// full config such as an earlier answer.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(untagged)]
pub(crate) enum VerifierInput {
    /// A preset, expanded when the feed is saved.
    Preset(PresetInput),
    /// A full config.
    Full(Verifier),
}

/// A verifier in its stored form, plus what its preset says about event IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Expanded {
    pub verifier: Verifier,
    /// Where the preset's provider puts its event ID; `None` for a full
    /// config.
    pub event_id_from: Option<EventIdSource>,
}

impl VerifierInput {
    /// Turns a preset into the full config it stands for.
    pub(crate) fn expand(self) -> Expanded {
        match self {
            Self::Full(verifier) => Expanded { verifier, event_id_from: None },
            Self::Preset(PresetInput { preset: Preset::Github, secrets }) => Expanded {
                verifier: Verifier::HmacBody(HmacBody {
                    header: "X-Hub-Signature-256".to_owned(),
                    algorithm: Algorithm::Sha256,
                    encoding: SignatureEncoding::Hex,
                    prefix: "sha256=".to_owned(),
                    secrets,
                    preset: Some(Preset::Github),
                }),
                event_id_from: Some(EventIdSource::Header("X-GitHub-Delivery".to_owned())),
            },
        }
    }

    /// Records every problem under `field`.
    pub(crate) fn check(&self, errors: &mut FieldErrors, field: &str) {
        match self {
            Self::Preset(input) => {
                check_secrets(errors, &format!("{field}.secrets"), &input.secrets);
            }
            Self::Full(Verifier::None) => {}
            Self::Full(Verifier::HmacBody(config)) => check_hmac_body(errors, field, config),
        }
    }
}

fn check_hmac_body(errors: &mut FieldErrors, field: &str, config: &HmacBody) {
    if http::HeaderName::from_bytes(config.header.as_bytes()).is_err() {
        errors.add(format!("{field}.header"), "must be a valid HTTP header name");
    }
    if config.prefix.chars().count() > MAX_PREFIX_CHARS || !config.prefix.is_ascii() {
        errors.add(
            format!("{field}.prefix"),
            format!("must be ASCII, at most {MAX_PREFIX_CHARS} characters"),
        );
    }
    check_secrets(errors, &format!("{field}.secrets"), &config.secrets);
}

fn check_secrets(errors: &mut FieldErrors, field: &str, secrets: &[String]) {
    if secrets.is_empty() || secrets.len() > MAX_SECRETS {
        errors.add(field, format!("must list 1 to {MAX_SECRETS} secret names"));
    }
    for (index, name) in secrets.iter().enumerate() {
        if !is_secret_name(name) {
            errors.add(
                format!("{field}[{index}]"),
                "must be a secret name: capital letters, digits and _, starting with a letter",
            );
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    if !secrets.iter().all(|name| seen.insert(name)) {
        errors.add(field, "must not repeat a name");
    }
}

/// True for the names `secrets.put` accepts: `^[A-Z][A-Z0-9_]{0,63}$`.
fn is_secret_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_uppercase())
        && name.len() <= 64
        && bytes.all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn parse(value: serde_json::Value) -> VerifierInput {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn the_github_preset_expands_to_an_hmac_config_with_a_label() {
        let expanded = parse(json!({ "preset": "github", "secrets": ["GH_SECRET"] })).expand();
        assert_eq!(
            serde_json::to_value(&expanded.verifier).unwrap(),
            json!({
                "kind": "hmac_body",
                "header": "X-Hub-Signature-256",
                "algorithm": "sha256",
                "encoding": "hex",
                "prefix": "sha256=",
                "secrets": ["GH_SECRET"],
                "preset": "github",
            }),
            "stored form"
        );
        assert_eq!(
            expanded.event_id_from,
            Some(EventIdSource::Header("X-GitHub-Delivery".to_owned())),
            "event id header"
        );
    }

    #[test]
    fn a_stored_config_is_valid_input() {
        let stored = json!({
            "kind": "hmac_body", "header": "X-Sig", "algorithm": "sha256",
            "encoding": "base64", "secrets": ["KEY"],
        });
        let expanded = parse(stored).expand();
        let Verifier::HmacBody(config) = expanded.verifier else { panic!("not hmac") };
        assert_eq!(config.prefix, "", "prefix defaults to empty");
        assert_eq!(expanded.event_id_from, None, "no preset, no event id");
        assert_eq!(parse(json!({ "kind": "none" })).expand().verifier, Verifier::None, "none");
    }

    #[test]
    fn unknown_presets_kinds_and_fields_do_not_parse() {
        for bad in [
            json!({ "preset": "gitlab", "secrets": ["A"] }),
            json!({ "preset": "github", "secrets": ["A"], "extra": 1 }),
            json!({ "kind": "hmac_template" }),
            json!({ "kind": "hmac_body", "header": "X", "algorithm": "sha1", "encoding": "hex", "secrets": ["A"] }),
            json!({ "kind": "hmac_body", "header": "X" }),
        ] {
            assert!(serde_json::from_value::<VerifierInput>(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn checks_names_headers_and_secret_lists() {
        let mut errors = FieldErrors::default();
        parse(json!({ "preset": "github", "secrets": [] })).check(&mut errors, "verifier");
        parse(json!({ "preset": "github", "secrets": ["lower", "A", "A"] }))
            .check(&mut errors, "p");
        parse(json!({
            "kind": "hmac_body", "header": "bad header", "algorithm": "sha256",
            "encoding": "hex", "prefix": "é", "secrets": ["A"],
        }))
        .check(&mut errors, "f");
        let fields: Vec<_> = errors.as_map().keys().map(String::as_str).collect();
        assert_eq!(
            fields,
            ["f.header", "f.prefix", "p.secrets", "p.secrets[0]", "verifier.secrets"],
            "fields with problems"
        );
    }
}
