//! Feature toggle operations.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::domain::{self, Feature, FeatureChange};
use super::store;
use crate::error::ApiError;
use crate::ids::WorkspaceId;
use crate::ops::{Access, Level, Method, OpCtx, Operation};
use crate::validate::Validate;

/// The features of a workspace.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct FeatureList {
    /// One per compiled-in module, in registration order.
    pub items: Vec<Feature>,
}

async fn current(cx: &OpCtx) -> Result<FeatureList, ApiError> {
    let scope = cx.workspace_scope()?;
    let disabled = store::disabled(cx.platform().db(), scope).await?;
    Ok(FeatureList { items: domain::describe(cx.platform().modules(), &disabled) })
}

/// The input of `workspaces.features.get`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct InWorkspace {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
}

impl Validate for InWorkspace {}

/// `GET /workspaces/{workspace_id}/features`
pub(crate) struct FeaturesGet;

impl Operation for FeaturesGet {
    type Input = InWorkspace;
    type Output = FeatureList;
    const ID: &'static str = "workspaces.features.get";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/features";
    const ACCESS: Access = Access::Workspace(Level::Read);
    const SUMMARY: &'static str = "List the workspace's features and which are on";
    const TAGS: &'static [&'static str] = &["workspaces"];

    async fn call(&self, cx: OpCtx, _input: InWorkspace) -> Result<FeatureList, ApiError> {
        current(&cx).await
    }
}

/// The input of `workspaces.features.put`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PutFeatures {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// Features to turn on or off. Features not listed keep their state.
    pub features: Vec<FeatureChange>,
}

impl Validate for PutFeatures {}

/// `PUT /workspaces/{workspace_id}/features`
pub(crate) struct FeaturesPut;

impl Operation for FeaturesPut {
    type Input = PutFeatures;
    type Output = FeatureList;
    const ID: &'static str = "workspaces.features.put";
    const METHOD: Method = Method::Put;
    const PATH: &'static str = "/workspaces/{workspace_id}/features";
    const ACCESS: Access = Access::Workspace(Level::Admin);
    const SUMMARY: &'static str = "Turn features on or off for the workspace";
    const TAGS: &'static [&'static str] = &["workspaces"];

    async fn call(&self, cx: OpCtx, input: PutFeatures) -> Result<FeatureList, ApiError> {
        domain::check_names(cx.platform().modules(), &input.features)?;
        let scope = cx.workspace_scope()?;
        let mut tx = cx.write().await?;
        for change in &input.features {
            store::set(&mut tx, scope, &change.name, change.enabled).await?;
        }
        tx.commit().await?;
        current(&cx).await
    }
}
