//! Fixtures for every preset and the ways verification fails.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signer as _, SigningKey};
use hmac::{Hmac, KeyInit, Mac};
use http::{HeaderMap, HeaderName, HeaderValue};
use serde_json::{Value, json};
use sha1::Sha1;
use sha2::{Digest as _, Sha256, Sha512};

use super::*;
use crate::domain::VerifierInput;

fn preset(name: &str, secret_names: &[&str]) -> Verifier {
    let input = json!({ "preset": name, "secrets": secret_names });
    serde_json::from_value::<VerifierInput>(input).unwrap().expand().verifier
}

fn full(config: Value) -> Verifier {
    let input = serde_json::from_value::<VerifierInput>(config).unwrap();
    let mut errors = FieldErrors::default();
    input.check(&mut errors, "v");
    assert!(errors.is_empty(), "{:?}", errors.as_map());
    input.expand().verifier
}

fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (name, value) in pairs {
        map.append(
            HeaderName::from_bytes(name.as_bytes()).unwrap(),
            HeaderValue::from_str(value).unwrap(),
        );
    }
    map
}

fn secrets<'a>(pairs: &[(&'a str, &'a str)]) -> BTreeMap<&'a str, &'a str> {
    pairs.iter().copied().collect()
}

const fn at(seconds: i64) -> UnixMillis {
    UnixMillis(seconds * 1000)
}

fn mac<M: Mac + KeyInit>(key: &[u8], message: &[u8]) -> Vec<u8> {
    let mut mac = M::new_from_slice(key).unwrap();
    mac.update(message);
    mac.finalize().into_bytes().to_vec()
}

fn sha256_hex(key: &str, message: &[u8]) -> String {
    hex::encode(mac::<Hmac<Sha256>>(key.as_bytes(), message))
}

// GitHub ("Validating webhook deliveries").
const GITHUB_SECRET: &str = "It's a Secret to Everybody";
const GITHUB_SIGNATURE: &str =
    "sha256=757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17";

#[test]
fn github_documentation_example() {
    let verified = preset("github", &["GH"]).verify(
        &headers(&[("x-hub-signature-256", GITHUB_SIGNATURE)]),
        b"Hello, World!",
        &secrets(&[("GH", GITHUB_SECRET)]),
        at(0),
    );
    assert_eq!(verified, Ok("hmac_body:GH".to_owned()));
}

#[test]
fn shopify_signs_the_body_in_base64() {
    let body = br#"{"id":820982911946154508}"#;
    let signature = STANDARD.encode(mac::<Hmac<Sha256>>(b"hush", body));
    let verified = preset("shopify", &["SHOP"]).verify(
        &headers(&[("X-Shopify-Hmac-Sha256", &signature)]),
        body,
        &secrets(&[("SHOP", "hush")]),
        at(0),
    );
    assert_eq!(verified, Ok("hmac_body:SHOP".to_owned()));
}

#[test]
fn linear_and_sentry_sign_the_body_in_bare_hex() {
    let body = br#"{"action":"create"}"#;
    for (name, header) in [("linear", "Linear-Signature"), ("sentry", "Sentry-Hook-Signature")] {
        let verified = preset(name, &["K"]).verify(
            &headers(&[(header, &sha256_hex("key", body))]),
            body,
            &secrets(&[("K", "key")]),
            at(0),
        );
        assert_eq!(verified, Ok("hmac_body:K".to_owned()), "{name}");
    }
}

fn stripe_header(secret: &str, timestamp: i64, body: &[u8], extra: &str) -> String {
    let signed = [format!("{timestamp}.").as_bytes(), body].concat();
    format!("t={timestamp},v1={}{extra}", sha256_hex(secret, &signed))
}

#[test]
fn stripe_accepts_any_of_several_v1_entries() {
    let body = br#"{"id":"evt_1","object":"event"}"#;
    let verifier = preset("stripe", &["STRIPE"]);
    let keys = secrets(&[("STRIPE", "whsec_test")]);
    let old = format!(",v1={}", sha256_hex("retired", b"x"));
    for header in [
        stripe_header("whsec_test", 1_700_000_000, body, ""),
        // The matching entry is last, and Stripe's test-mode `v0` is skipped.
        format!(
            "t=1700000000,v0=aa,v1={},v1={}",
            sha256_hex("retired", b"x"),
            sha256_hex("whsec_test", &[b"1700000000.".as_slice(), body].concat())
        ),
        stripe_header("whsec_test", 1_700_000_000, body, &old),
    ] {
        let outcome = verifier.verify(
            &headers(&[("Stripe-Signature", &header)]),
            body,
            &keys,
            at(1_700_000_100),
        );
        assert_eq!(outcome, Ok("hmac_template:STRIPE".to_owned()), "{header}");
    }
}

#[test]
fn stripe_rejects_a_stale_or_future_timestamp_and_a_missing_t() {
    let body = b"{}";
    let verifier = preset("stripe", &["S"]);
    let keys = secrets(&[("S", "k")]);
    let header = stripe_header("k", 1_700_000_000, body, "");
    let signed = headers(&[("Stripe-Signature", &header)]);
    assert_eq!(
        verifier.verify(&signed, body, &keys, at(1_700_000_300)),
        Ok("hmac_template:S".to_owned()),
        "edge"
    );
    assert_eq!(
        verifier.verify(&signed, body, &keys, at(1_700_000_301)),
        Err(Rejection::Stale),
        "late"
    );
    assert_eq!(
        verifier.verify(&signed, body, &keys, at(1_699_999_699)),
        Err(Rejection::Stale),
        "early"
    );
    let no_t = format!("v1={}", sha256_hex("k", b".{}"));
    assert_eq!(
        verifier.verify(&headers(&[("Stripe-Signature", &no_t)]), body, &keys, at(1_700_000_000)),
        Err(Rejection::NoTimestamp)
    );
}

// Slack ("Verifying requests from Slack").
const SLACK_SECRET: &str = "8f742231b10e8888abcd99yyyzzz85a5";
const SLACK_BODY: &str = "token=xyzz0WbapA4vBCDEFasx0q6G&team_id=T1DC2JH3J&team_domain=testteamnow&channel_id=G8PSS9T3V&channel_name=foobar&user_id=U2CERLKJA&user_name=roadrunner&command=%2Fwebhook-collect&text=&response_url=https%3A%2F%2Fhooks.slack.com%2Fcommands%2FT1DC2JH3J%2F397700885554%2F96rGlfmibIGlgcZRskXaIFfN&trigger_id=398738663015.47445629121.803a0bc887a14d10d2c447fce8b6703c";
const SLACK_SIGNATURE: &str = "v0=a2114d57b48eac39b9ad189dd8316235a7b4a8d21a10bd27519666489c69b503";

#[test]
fn slack_documentation_example() {
    let request = headers(&[
        ("X-Slack-Signature", SLACK_SIGNATURE),
        ("X-Slack-Request-Timestamp", "1531420618"),
    ]);
    let verifier = preset("slack", &["SLACK"]);
    let keys = secrets(&[("SLACK", SLACK_SECRET)]);
    assert_eq!(
        verifier.verify(&request, SLACK_BODY.as_bytes(), &keys, at(1_531_420_620)),
        Ok("hmac_template:SLACK".to_owned())
    );
    assert_eq!(
        verifier.verify(&request, SLACK_BODY.as_bytes(), &keys, at(1_531_421_000)),
        Err(Rejection::Stale),
        "the example is old"
    );
    let bare = headers(&[
        ("X-Slack-Signature", SLACK_SIGNATURE.trim_start_matches("v0=")),
        ("X-Slack-Request-Timestamp", "1531420618"),
    ]);
    assert_eq!(
        verifier.verify(&bare, SLACK_BODY.as_bytes(), &keys, at(1_531_420_620)),
        Err(Rejection::NoSignature),
        "without the v0= prefix"
    );
}

// Standard Webhooks test vector (the one in the Svix and standard-webhooks libraries).
const SW_SECRET: &str = "whsec_MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw";
const SW_ID: &str = "msg_p5jXN8AQM9LWM0D4loKWxJek";
const SW_TIMESTAMP: &str = "1614265330";
const SW_BODY: &str = r#"{"test": 2432232314}"#;
const SW_SIGNATURE: &str = "v1,g0hM9SsE+OTPJTGt/tmIKtSyZlE3uFJELVlNIOLJ1OE=";

fn sw_request(signature: &str) -> HeaderMap {
    headers(&[
        ("webhook-id", SW_ID),
        ("webhook-timestamp", SW_TIMESTAMP),
        ("webhook-signature", signature),
    ])
}

#[test]
fn standard_webhooks_specification_example() {
    for name in ["standard_webhooks", "gitlab_signing"] {
        let verifier = preset(name, &["SW"]);
        let keys = secrets(&[("SW", SW_SECRET)]);
        assert_eq!(
            verifier.verify(
                &sw_request(SW_SIGNATURE),
                SW_BODY.as_bytes(),
                &keys,
                at(1_614_265_400)
            ),
            Ok("hmac_template:SW".to_owned()),
            "{name}"
        );
        let several = format!("v1,AAAA v2,{} {SW_SIGNATURE}", "BBBB");
        assert_eq!(
            verifier.verify(&sw_request(&several), SW_BODY.as_bytes(), &keys, at(1_614_265_400)),
            Ok("hmac_template:SW".to_owned()),
            "{name}: second entry, extra version ignored"
        );
        let no_prefix = secrets(&[("SW", SW_SECRET.trim_start_matches("whsec_"))]);
        assert_eq!(
            verifier.verify(
                &sw_request(SW_SIGNATURE),
                SW_BODY.as_bytes(),
                &no_prefix,
                at(1_614_265_400)
            ),
            Ok("hmac_template:SW".to_owned()),
            "{name}: secret without whsec_"
        );
    }
}

#[test]
fn standard_webhooks_fails_on_a_changed_id_body_or_secret() {
    let verifier = preset("standard_webhooks", &["SW"]);
    let keys = secrets(&[("SW", SW_SECRET)]);
    let now = at(1_614_265_400);
    assert_eq!(
        verifier.verify(&sw_request(SW_SIGNATURE), b"{}", &keys, now),
        Err(Rejection::NoMatch),
        "body"
    );
    let other_id = headers(&[
        ("webhook-id", "msg_other"),
        ("webhook-timestamp", SW_TIMESTAMP),
        ("webhook-signature", SW_SIGNATURE),
    ]);
    assert_eq!(
        verifier.verify(&other_id, SW_BODY.as_bytes(), &keys, now),
        Err(Rejection::NoMatch),
        "id"
    );
    let wrong = secrets(&[("SW", "whsec_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA")]);
    assert_eq!(
        verifier.verify(&sw_request(SW_SIGNATURE), SW_BODY.as_bytes(), &wrong, now),
        Err(Rejection::NoMatch),
        "secret"
    );
    let no_id =
        headers(&[("webhook-timestamp", SW_TIMESTAMP), ("webhook-signature", SW_SIGNATURE)]);
    assert_eq!(
        verifier.verify(&no_id, SW_BODY.as_bytes(), &keys, now),
        Err(Rejection::NoId),
        "no id"
    );
    assert_eq!(
        verifier.verify(&sw_request(SW_SIGNATURE), SW_BODY.as_bytes(), &keys, at(1_614_266_000)),
        Err(Rejection::Stale),
        "stale"
    );
    assert_eq!(
        verifier.verify(&sw_request("v1a,AAAA"), SW_BODY.as_bytes(), &keys, now),
        Err(Rejection::NoSignature),
        "only unknown versions"
    );
}

#[test]
fn gitlab_token_compares_the_header_with_each_secret() {
    let verifier = preset("gitlab_token", &["OLD", "NEW"]);
    let keys = secrets(&[("OLD", "retired"), ("NEW", "s3cret")]);
    let ok =
        |token: &str| verifier.verify(&headers(&[("X-Gitlab-Token", token)]), b"", &keys, at(0));
    assert_eq!(ok("s3cret"), Ok("static_token:NEW".to_owned()));
    assert_eq!(ok("retired"), Ok("static_token:OLD".to_owned()), "rotation");
    assert_eq!(ok("s3cre"), Err(Rejection::NoMatch), "prefix");
    assert_eq!(ok("s3cret!"), Err(Rejection::NoMatch), "longer");
    assert_eq!(verifier.verify(&HeaderMap::new(), b"", &keys, at(0)), Err(Rejection::NoSignature));
    let empty = secrets(&[("NEW", "")]);
    assert_eq!(
        preset("gitlab_token", &["NEW"]).verify(
            &headers(&[("X-Gitlab-Token", "")]),
            b"",
            &empty,
            at(0)
        ),
        Err(Rejection::NoMatch),
        "an empty secret never matches"
    );
}

fn discord_key() -> SigningKey {
    SigningKey::from_bytes(&[7; 32])
}

fn discord_request(key: &SigningKey, timestamp: &str, body: &[u8]) -> HeaderMap {
    let signature = key.sign(&[timestamp.as_bytes(), body].concat());
    headers(&[
        ("X-Signature-Ed25519", &hex::encode(signature.to_bytes())),
        ("X-Signature-Timestamp", timestamp),
    ])
}

#[test]
fn discord_verifies_hex_public_keys_in_any_listed_secret() {
    let body = br#"{"type":1}"#;
    let key = discord_key();
    let request = discord_request(&key, "1700000000", body);
    let verifier = preset("discord", &["OLD", "DISCORD"]);
    let public = hex::encode(key.verifying_key().to_bytes());
    let other = hex::encode(SigningKey::from_bytes(&[9; 32]).verifying_key().to_bytes());
    let keys = secrets(&[("OLD", &other), ("DISCORD", &public)]);
    // Discord documents no tolerance, so an old timestamp passes.
    assert_eq!(
        verifier.verify(&request, body, &keys, at(1_800_000_000)),
        Ok("ed25519:DISCORD".to_owned())
    );
    assert_eq!(
        verifier.verify(&request, br#"{"type":2}"#, &keys, at(0)),
        Err(Rejection::NoMatch),
        "tampered"
    );
    assert_eq!(
        verifier.verify(&request, body, &secrets(&[("OLD", &other)]), at(0)),
        Err(Rejection::NoMatch),
        "wrong key"
    );
    assert_eq!(
        verifier.verify(&HeaderMap::new(), body, &keys, at(0)),
        Err(Rejection::NoSignature),
        "no headers"
    );
    let no_time = headers(&[("X-Signature-Ed25519", &hex::encode(key.sign(b"x").to_bytes()))]);
    assert_eq!(
        verifier.verify(&no_time, body, &keys, at(0)),
        Err(Rejection::NoTimestamp),
        "no timestamp"
    );
    let other_time = discord_request(&key, "1700000000", body);
    let mut moved = other_time;
    moved.insert("X-Signature-Timestamp", HeaderValue::from_static("1700000001"));
    assert_eq!(
        verifier.verify(&moved, body, &keys, at(0)),
        Err(Rejection::NoMatch),
        "timestamp is signed"
    );
}

#[test]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "the template placeholders are not format args"
)]
fn ed25519_standard_webhooks_signs_the_endpoint_id_and_takes_whpk_or_base64_keys() {
    let key = SigningKey::from_bytes(&[3; 32]);
    let verifier = full(json!({
        "kind": "ed25519",
        "signature_header": "webhook-signature", "timestamp_header": "webhook-timestamp",
        "id_header": "webhook-id", "endpoint_id": "ep_1",
        "template": "{endpoint_id}.{id}.{timestamp}.{body}",
        "encoding": "base64", "format": "standard_webhooks", "prehash": "sha256",
        "tolerance_secs": 300, "public_keys": ["PK"],
    }));
    let body = br#"{"a":1}"#;
    let sign = |endpoint: &str| {
        let message = format!("{endpoint}.msg_1.1700000000.{}", std::str::from_utf8(body).unwrap());
        let digest = Sha256::digest(message.as_bytes());
        let signature = STANDARD.encode(key.sign(&digest).to_bytes());
        headers(&[
            ("webhook-id", "msg_1"),
            ("webhook-timestamp", "1700000000"),
            ("webhook-signature", &format!("v1,AAAA v2a,{signature}")),
        ])
    };
    let raw = STANDARD.encode(key.verifying_key().to_bytes());
    for stored in [raw.clone(), format!("whpk_{raw}"), hex::encode(key.verifying_key().to_bytes())]
    {
        let keys = secrets(&[("PK", &stored)]);
        assert_eq!(
            verifier.verify(&sign("ep_1"), body, &keys, at(1_700_000_010)),
            Ok("ed25519:PK".to_owned()),
            "{stored}"
        );
        assert_eq!(
            verifier.verify(&sign("ep_2"), body, &keys, at(1_700_000_010)),
            Err(Rejection::NoMatch),
            "other endpoint"
        );
        assert_eq!(
            verifier.verify(&sign("ep_1"), body, &keys, at(1_700_001_000)),
            Err(Rejection::Stale),
            "stale"
        );
    }
    let garbage = secrets(&[("PK", "not a key")]);
    assert_eq!(
        verifier.verify(&sign("ep_1"), body, &garbage, at(1_700_000_010)),
        Err(Rejection::NoMatch),
        "unusable key"
    );
}

#[test]
fn hmac_body_supports_sha1_and_sha512_in_base64_or_hex() {
    for (algorithm, signature) in [
        ("sha1", hex::encode(mac::<Hmac<Sha1>>(b"k", b"body"))),
        ("sha512", hex::encode(mac::<Hmac<Sha512>>(b"k", b"body"))),
    ] {
        let verifier = full(json!({
            "kind": "hmac_body", "header": "X-Sig", "algorithm": algorithm,
            "encoding": "hex", "prefix": "sig=", "secrets": ["K"],
        }));
        let request = headers(&[("X-Sig", &format!("sig={signature}"))]);
        assert_eq!(
            verifier.verify(&request, b"body", &secrets(&[("K", "k")]), at(0)),
            Ok("hmac_body:K".to_owned()),
            "{algorithm}"
        );
        assert_eq!(
            verifier.verify(&request, b"bodY", &secrets(&[("K", "k")]), at(0)),
            Err(Rejection::NoMatch),
            "{algorithm} tampered"
        );
    }
}

#[test]
fn hmac_template_supports_plain_signatures_and_base64_secrets() {
    let verifier = full(json!({
        "kind": "hmac_template", "algorithm": "sha512", "encoding": "base64",
        "template": "{id}|{timestamp}|{body}",
        "signature": { "header": "X-Sig", "format": "plain" },
        "timestamp": { "header": "X-Time" }, "id_header": "X-Id", "tolerance_secs": 60,
        "secret_encoding": "base64", "secrets": ["K"],
    }));
    let signature = STANDARD.encode(mac::<Hmac<Sha512>>(b"raw key", b"d1|1000|payload"));
    let request = headers(&[("X-Sig", &signature), ("X-Time", "1000"), ("X-Id", "d1")]);
    let encoded_key = STANDARD.encode(b"raw key");
    let keys = secrets(&[("K", &encoded_key)]);
    assert_eq!(
        verifier.verify(&request, b"payload", &keys, at(1030)),
        Ok("hmac_template:K".to_owned())
    );
    assert_eq!(
        verifier.verify(&request, b"payload", &keys, at(1061)),
        Err(Rejection::Stale),
        "tolerance 60"
    );
    assert_eq!(
        verifier.verify(&request, b"payload", &secrets(&[("K", "%%%")]), at(1030)),
        Err(Rejection::NoMatch),
        "a secret that is not base64 is skipped"
    );
}

#[test]
fn a_rotation_with_two_secrets_accepts_both_and_skips_missing_ones() {
    let verifier = preset("stripe", &["OLD", "GONE", "NEW"]);
    let keys = secrets(&[("OLD", "old"), ("NEW", "new")]);
    for (secret, expected) in [("old", "OLD"), ("new", "NEW")] {
        let header = stripe_header(secret, 100, b"{}", "");
        assert_eq!(
            verifier.verify(&headers(&[("Stripe-Signature", &header)]), b"{}", &keys, at(100)),
            Ok(format!("hmac_template:{expected}"))
        );
    }
    let header = stripe_header("third", 100, b"{}", "");
    assert_eq!(
        verifier.verify(&headers(&[("Stripe-Signature", &header)]), b"{}", &keys, at(100)),
        Err(Rejection::NoMatch)
    );
}

#[test]
fn none_accepts_everything_without_secrets() {
    assert!(!Verifier::None.needs_secrets(), "no secrets");
    assert!(preset("github", &["A"]).needs_secrets(), "secrets");
    assert_eq!(
        Verifier::None.verify(&HeaderMap::new(), b"", &BTreeMap::new(), at(0)),
        Ok("none".to_owned())
    );
}

#[test]
fn bad_configs_are_named_field_by_field() {
    let bad = |config: Value| {
        let mut errors = FieldErrors::default();
        serde_json::from_value::<VerifierInput>(config).unwrap().check(&mut errors, "v");
        errors.as_map().keys().cloned().collect::<Vec<_>>()
    };
    let template = json!({
        "kind": "hmac_template", "algorithm": "sha256", "encoding": "hex",
        "template": "{timestamp}.{body}",
        "signature": { "header": "X", "format": "stripe" },
        "timestamp": "signature", "secrets": ["K"],
    });
    assert!(bad(template.clone()).is_empty(), "the base config is valid");
    let with = |key: &str, value: Value| {
        let mut config = template.clone();
        config[key] = value;
        bad(config)
    };
    assert_eq!(with("template", json!("{id}.{body}")), ["v.id_header"], "id needs a header");
    assert_eq!(with("template", json!("{nope}")), ["v.template"]);
    assert_eq!(with("timestamp", json!({ "header": "T" })), ["v.timestamp"], "stripe reads t=");
    assert_eq!(with("tolerance_secs", json!(0)), ["v.tolerance_secs"]);
    assert_eq!(
        with("signature", json!({ "header": "X", "format": "prefixed" })),
        ["v.signature.prefix", "v.timestamp"]
    );
    assert_eq!(
        with("signature", json!({ "header": "X", "format": "standard_webhooks" })),
        ["v.encoding", "v.timestamp"],
        "hex is not Standard Webhooks"
    );
    let ed = json!({
        "kind": "ed25519", "signature_header": "S", "timestamp_header": "T",
        "template": "{endpoint_id}{body}", "encoding": "hex", "format": "plain",
        "public_keys": ["K"],
    });
    assert_eq!(bad(ed), ["v.endpoint_id"], "endpoint_id needs a literal");
}

#[test]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "the template placeholders are not format args"
)]
fn standard_webhooks_v2a_matches_the_published_vector() {
    let verifier = full(json!({
        "kind": "ed25519",
        "signature_header": "webhook-signature", "timestamp_header": "webhook-timestamp",
        "id_header": "webhook-id", "endpoint_id": "ep_2fVZdC8Kx9TR4ZoCqHWt3NnLgRb",
        "template": "{endpoint_id}.{id}.{timestamp}.{body}",
        "encoding": "base64", "format": "standard_webhooks", "prehash": "sha256",
        "tolerance_secs": 300, "public_keys": ["PK"],
    }));
    let body = br#"{"type":"contact.created","timestamp":"2022-11-03T20:26:10.344522Z","data":{"id":"1f81eb52-5198-4599-803e-771906343485"}}"#;
    let signed = [
        b"ep_2fVZdC8Kx9TR4ZoCqHWt3NnLgRb.msg_2KWPBgLlAfxdpx2AI54pPJ85f4W.1674087231.".as_slice(),
        body,
    ]
    .concat();
    assert_eq!(
        STANDARD.encode(Sha256::digest(&signed)),
        "YXCi5iN+rjB+iEb6bvg1XbWbVBL+r2S+as3k3n1Ih/A=",
        "the published hash of the signed string"
    );
    let request = headers(&[
        ("webhook-id", "msg_2KWPBgLlAfxdpx2AI54pPJ85f4W"),
        ("webhook-timestamp", "1674087231"),
        (
            "webhook-signature",
            "v1,K5oZfzN95Z9UVu1EsfQmfVNQhnkZ2pj9o9NDN/H/pI4= v2a,kG9XaxZjAEpKB8KeQQb5G1Xp73YH5Rf5gxoWe7cg1kYMiyspdtZXe9w+dAwKeOurAwxfqmlOG/QR4m9s37DzAg==",
        ),
    ]);
    let keys = secrets(&[("PK", "whpk_uWKK13PfwqyOgrqT0OrWKcS2uVD7e89+oUKnkoPjx7w=")]);
    assert_eq!(
        verifier.verify(&request, body, &keys, at(1_674_087_231)),
        Ok("ed25519:PK".to_owned())
    );
}

#[test]
fn standard_webhooks_format_requires_the_sha256_prehash() {
    let input: VerifierInput = serde_json::from_value(json!({
        "kind": "ed25519", "signature_header": "S", "timestamp_header": "T",
        "template": "{body}", "encoding": "base64", "format": "standard_webhooks",
        "public_keys": ["K"],
    }))
    .unwrap();
    let mut errors = FieldErrors::default();
    input.check(&mut errors, "v");
    assert_eq!(errors.as_map().keys().map(String::as_str).collect::<Vec<_>>(), ["v.prehash"]);
}

#[test]
fn stripe_ignores_v0_entries() {
    let body = b"{}";
    let signed = sha256_hex("k", &[b"100.".as_slice(), body].concat());
    let header = format!("t=100,v0={signed}");
    assert_eq!(
        preset("stripe", &["S"]).verify(
            &headers(&[("Stripe-Signature", &header)]),
            body,
            &secrets(&[("S", "k")]),
            at(100_000),
        ),
        Err(Rejection::NoSignature),
        "a valid signature under v0 does not count"
    );
}
