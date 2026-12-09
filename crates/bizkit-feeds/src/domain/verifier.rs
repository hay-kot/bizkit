//! How a feed checks that a delivery comes from its sender.

use bizkit_core::validate::FieldErrors;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::EventIdSource;
use super::presets::Preset;
use super::verify::{Ed25519, HmacBody, HmacTemplate, StaticToken};

/// The most secrets a verifier lists. Rotation needs two; the rest is slack.
const MAX_SECRETS: usize = 10;

/// How a feed verifies deliveries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Verifier {
    /// Trust every delivery. The key in the ingest URL is the only gate.
    None,
    /// A header that equals a shared token.
    StaticToken(StaticToken),
    /// An HMAC of the raw body in a header.
    HmacBody(HmacBody),
    /// An HMAC over a template of timestamp, delivery ID and body.
    HmacTemplate(HmacTemplate),
    /// An Ed25519 signature over a template, checked with a public key.
    Ed25519(Ed25519),
    /// A script on `feeds.verify` decides. No secrets are listed here: the
    /// script reads the ones it needs.
    Script,
}

/// A preset and the secrets that hold its key.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PresetInput {
    /// The provider.
    pub preset: Preset,
    /// Names of project secrets that may hold the key. For `discord` these
    /// hold the application's public key.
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
    /// config or a provider without one.
    pub event_id_from: Option<EventIdSource>,
}

impl VerifierInput {
    /// Turns a preset into the full config it stands for.
    pub(crate) fn expand(self) -> Expanded {
        match self {
            Self::Full(verifier) => Expanded { verifier, event_id_from: None },
            Self::Preset(PresetInput { preset, secrets }) => preset.expand(secrets),
        }
    }

    /// Records every problem under `field`.
    pub(crate) fn check(&self, errors: &mut FieldErrors, field: &str) {
        match self {
            Self::Preset(input) => {
                check_secrets(errors, &format!("{field}.secrets"), &input.secrets);
            }
            Self::Full(verifier) => verifier.check(errors, field),
        }
    }
}

impl Verifier {
    /// The preset this config came from, if it carries the label.
    pub(crate) const fn preset(&self) -> Option<Preset> {
        match self {
            Self::StaticToken(config) => config.preset,
            Self::HmacBody(config) => config.preset,
            Self::HmacTemplate(config) => config.preset,
            Self::Ed25519(config) => config.preset,
            Self::None | Self::Script => None,
        }
    }

    fn check(&self, errors: &mut FieldErrors, field: &str) {
        match self {
            Self::None | Self::Script => {}
            Self::StaticToken(config) => config.check(errors, field),
            Self::HmacBody(config) => config.check(errors, field),
            Self::HmacTemplate(config) => config.check(errors, field),
            Self::Ed25519(config) => config.check(errors, field),
        }
    }
}

pub(super) fn check_secrets(errors: &mut FieldErrors, field: &str, secrets: &[String]) {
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
            json!({ "kind": "hmac_body", "header": "X", "algorithm": "md5", "encoding": "hex", "secrets": ["A"] }),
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
