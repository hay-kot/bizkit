//! Try a feed's verifier on a pasted request.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bizkit_core::ApiError;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, OpCtx, Operation};
use bizkit_core::validate::{FieldErrors, Validate};
use http::{HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::domain::FeedId;
use crate::store;

/// The request's headers, as pairs or as an object.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(untagged)]
pub(crate) enum PastedHeaders {
    /// `[["name", "value"], ...]`; a name may repeat.
    Pairs(Vec<[String; 2]>),
    /// `{"name": "value"}`.
    Object(BTreeMap<String, String>),
}

impl PastedHeaders {
    fn to_map(&self, errors: &mut FieldErrors) -> HeaderMap {
        let pairs: Vec<(&str, &str)> = match self {
            Self::Pairs(pairs) => pairs.iter().map(|[k, v]| (k.as_str(), v.as_str())).collect(),
            Self::Object(map) => map.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect(),
        };
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            match (HeaderName::from_bytes(name.trim().as_bytes()), HeaderValue::from_str(value)) {
                (Ok(name), Ok(value)) => {
                    map.append(name, value);
                }
                _ => errors.add("headers", format!("`{name}` is not a valid header")),
            }
        }
        map
    }
}

/// The input of `feeds.test_verify`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TestVerify {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The feed whose verifier runs.
    pub feed_id: FeedId,
    /// The pasted request's headers.
    pub headers: PastedHeaders,
    /// The pasted request's body as text. Leave it out when `body_base64` is
    /// set.
    #[serde(default)]
    pub body: String,
    /// The body as base64, for bytes that are not UTF-8.
    pub body_base64: Option<String>,
}

impl TestVerify {
    fn body_bytes(&self, errors: &mut FieldErrors) -> Vec<u8> {
        let Some(encoded) = &self.body_base64 else { return self.body.as_bytes().to_vec() };
        if !self.body.is_empty() {
            errors.add("body", "give `body` or `body_base64`, not both");
        }
        STANDARD.decode(encoded.trim()).unwrap_or_else(|_| {
            errors.add("body_base64", "must be standard base64");
            Vec::new()
        })
    }
}

impl Validate for TestVerify {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        self.headers.to_map(&mut errors);
        self.body_bytes(&mut errors);
        errors.into_result()
    }
}

/// What the verifier made of the pasted request.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct TestVerifyResult {
    /// True when the verifier would accept the request.
    pub ok: bool,
    /// What vouched for it, as `<kind>:<secret name>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified_by: Option<String>,
    /// Why it failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// `POST /workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/test-verify`
pub(crate) struct FeedsTestVerify;

impl Operation for FeedsTestVerify {
    type Input = TestVerify;
    type Output = TestVerifyResult;
    const ID: &'static str = "feeds.test_verify";
    const METHOD: Method = Method::Post;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/test-verify";
    // Write, not read: with a read token this would let a caller test guesses
    // against a static token.
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Run a feed's verifier on a pasted request, storing nothing";
    const TAGS: &'static [&'static str] = &["feeds"];

    async fn call(&self, cx: OpCtx, input: TestVerify) -> Result<TestVerifyResult, ApiError> {
        let scope = cx.project_scope()?;
        let feed = store::get_feed(cx.platform().db().read(), scope, input.feed_id)
            .await?
            .ok_or(ApiError::NotFound)?;
        let mut errors = FieldErrors::default();
        let headers = input.headers.to_map(&mut errors);
        let body = input.body_bytes(&mut errors);
        errors.into_result().map_err(ApiError::from)?;

        let opened = if feed.verifier.needs_secrets() {
            cx.platform().secrets().open_all(scope).await.map_err(ApiError::Internal)?.values
        } else {
            BTreeMap::new()
        };
        let secrets: BTreeMap<&str, &str> =
            opened.iter().map(|(name, value)| (name.as_str(), value.expose())).collect();
        Ok(match feed.verifier.verify(&headers, &body, &secrets, cx.now()) {
            Ok(verified_by) => {
                TestVerifyResult { ok: true, verified_by: Some(verified_by), reason: None }
            }
            Err(rejection) => TestVerifyResult {
                ok: false,
                verified_by: None,
                reason: Some(rejection.reason().to_owned()),
            },
        })
    }
}
