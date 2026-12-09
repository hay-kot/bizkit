//! Published vectors and spec rules for signature formats.

use super::*;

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
