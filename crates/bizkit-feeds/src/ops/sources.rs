//! Choose which captured records a feed mirrors.

use bizkit_core::db::ProjectScope;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, NoContent, OpCtx, Operation, Success};
use bizkit_core::validate::{FieldErrors, Validate};
use bizkit_core::{ApiError, Platform};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::feeds::FeedPath;
use crate::domain::{FeedId, FeedSource};
use crate::store;

/// The sources of a feed, or the feeds of a source.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct SourceList {
    /// By source kind and ID, or by feed ID.
    pub items: Vec<FeedSource>,
}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/sources`
pub(crate) struct SourcesList;

impl Operation for SourcesList {
    type Input = FeedPath;
    type Output = SourceList;
    const ID: &'static str = "feeds.sources.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/sources";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "List the sources a feed mirrors, such as forms";
    const TAGS: &'static [&'static str] = &["feeds"];

    async fn call(&self, cx: OpCtx, input: FeedPath) -> Result<SourceList, ApiError> {
        let db = cx.platform().db().read();
        let scope = cx.project_scope()?;
        store::get_feed(db, scope, input.feed_id).await?.ok_or(ApiError::NotFound)?;
        Ok(SourceList { items: store::list_for_feed(db, scope, input.feed_id).await? })
    }
}

/// The input of the operations that name one feed and one source.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourcePath {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The feed.
    pub feed_id: FeedId,
    /// The source's kind, such as `forms.form`.
    pub source_kind: String,
    /// The source's ID.
    pub source_id: String,
}

impl Validate for SourcePath {}

/// `PUT /workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/sources/{source_kind}/{source_id}`
///
/// Adding a source the feed already mirrors changes nothing.
pub(crate) struct SourcesPut;

impl Operation for SourcesPut {
    type Input = SourcePath;
    type Output = FeedSource;
    const ID: &'static str = "feeds.sources.put";
    const METHOD: Method = Method::Put;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/sources/{source_kind}/{source_id}";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Mirror a source into a feed: its captured records, such as a form's inbox submissions, become events";
    const TAGS: &'static [&'static str] = &["feeds"];

    async fn call(&self, cx: OpCtx, input: SourcePath) -> Result<FeedSource, ApiError> {
        let scope = cx.project_scope()?;
        let source_id =
            resolve_source(cx.platform(), scope, &input.source_kind, &input.source_id).await?;
        let mut tx = cx.write().await?;
        if !store::add_source(&mut tx, scope, input.feed_id, &input.source_kind, &source_id).await?
        {
            return Err(ApiError::NotFound);
        }
        tx.commit().await?;
        Ok(FeedSource { feed_id: input.feed_id, source_kind: input.source_kind, source_id })
    }
}

/// Checks that the kind is one scripts can bind to and that the entity is
/// in the project. Returns the entity's canonical ID.
async fn resolve_source(
    platform: &Platform,
    scope: &ProjectScope,
    kind: &str,
    id: &str,
) -> Result<String, ApiError> {
    let Some((target, resolver)) = platform.hook_target_kind(kind) else {
        return Err(field_error("source_kind", format!("{kind} is not a kind of source")));
    };
    let found = resolver.find(platform, &scope.workspace(), &[id.trim().to_owned()]).await?;
    found
        .into_iter()
        .find(|entity| entity.project_id == scope.project_id())
        .map(|entity| entity.id)
        .ok_or_else(|| {
            field_error("source_id", format!("no {} in this project with ID {id}", target.noun))
        })
}

fn field_error(field: &str, message: String) -> ApiError {
    let mut errors = FieldErrors::default();
    errors.add(field, message);
    ApiError::Validation(errors)
}

/// `DELETE /workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/sources/{source_kind}/{source_id}`
pub(crate) struct SourcesDelete;

impl Operation for SourcesDelete {
    type Input = SourcePath;
    type Output = NoContent;
    const ID: &'static str = "feeds.sources.delete";
    const METHOD: Method = Method::Delete;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/sources/{source_kind}/{source_id}";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Stop mirroring a source into a feed; stored events stay";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["feeds"];

    async fn call(&self, cx: OpCtx, input: SourcePath) -> Result<NoContent, ApiError> {
        let mut tx = cx.write().await?;
        let removed = store::remove_source(
            &mut tx,
            cx.project_scope()?,
            input.feed_id,
            &input.source_kind,
            &input.source_id,
        )
        .await?;
        tx.commit().await?;
        if removed { Ok(NoContent) } else { Err(ApiError::NotFound) }
    }
}

/// The input of `feeds.sources.find`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FindSources {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The source's kind, such as `forms.form`.
    pub source_kind: String,
    /// The source's ID.
    pub source_id: String,
}

impl Validate for FindSources {}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/feeds/sources`
pub(crate) struct SourcesFind;

impl Operation for SourcesFind {
    type Input = FindSources;
    type Output = SourceList;
    const ID: &'static str = "feeds.sources.find";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/feeds/sources";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "List the feeds that mirror one source, such as a form";
    const TAGS: &'static [&'static str] = &["feeds"];

    async fn call(&self, cx: OpCtx, input: FindSources) -> Result<SourceList, ApiError> {
        let items = store::feeds_of_source(
            cx.platform().db().read(),
            cx.project_scope()?,
            &input.source_kind,
            &input.source_id,
        )
        .await?;
        Ok(SourceList { items })
    }
}
