//! A shared token in one header, such as GitLab's `X-Gitlab-Token`.

use std::collections::BTreeMap;

use bizkit_core::validate::FieldErrors;
use http::HeaderMap;
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq as _;
use utoipa::ToSchema;

use super::{Rejection, check_header_name, header_text};
use crate::domain::presets::Preset;
use crate::domain::verifier::check_secrets;

/// A header that must equal one of the listed secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct StaticToken {
    /// The header that carries the token.
    pub header: String,
    /// Names of project secrets that may hold the token.
    pub secrets: Vec<String>,
    /// The preset this config came from, kept as a label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<Preset>,
}

impl StaticToken {
    pub(crate) fn check(&self, errors: &mut FieldErrors, field: &str) {
        check_header_name(errors, &format!("{field}.header"), &self.header);
        check_secrets(errors, &format!("{field}.secrets"), &self.secrets);
    }

    pub(crate) fn verify(
        &self,
        headers: &HeaderMap,
        secrets: &BTreeMap<&str, &str>,
    ) -> Result<String, Rejection> {
        let token = header_text(headers, &self.header).ok_or(Rejection::NoSignature)?;
        let mut matched = None;
        // Every listed secret is compared, so the time does not say which
        // one matched.
        for name in &self.secrets {
            let Some(secret) = secrets.get(name.as_str()) else { continue };
            let equal = !secret.is_empty() && bool::from(token.as_bytes().ct_eq(secret.as_bytes()));
            if equal && matched.is_none() {
                matched = Some(name);
            }
        }
        matched.map(|name| format!("static_token:{name}")).ok_or(Rejection::NoMatch)
    }
}
