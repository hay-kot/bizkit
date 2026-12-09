//! Create, read, change and delete feeds.

use bizkit_core::ApiError;
use bizkit_core::db::ProjectScope;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, NoContent, OpCtx, Operation, Success};
use bizkit_core::validate::{FieldErrors, Validate, check_name};
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

use super::FeedsInProject;
use crate::domain::{
    DEFAULT_MAX_BODY_BYTES, EventIdSource, Expanded, Feed, FeedId, FeedRow, VerifierInput,
    check_max_body_bytes, check_retention_count, check_retention_days, new_public_key,
};
use crate::store::{self, NewFeed};

/// The server's public address for ingest URLs, or empty for path-only URLs.
fn public_url(cx: &OpCtx) -> &str {
    cx.platform().config().public_url.as_ref().map_or("", |url| url.as_str())
}

fn check_event_id_from(errors: &mut FieldErrors, source: Option<&EventIdSource>) {
    if let Some(source) = source {
        source.check(errors, "event_id_from");
    }
}

/// Tells a field left out from a field set to `null`: left out is `None`,
/// `null` is `Some(None)`.
#[expect(clippy::option_option, reason = "a PATCH tells a missing field from a null one")]
fn nullable<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(deserializer).map(Some)
}

/// The feeds of a project.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct FeedList {
    /// By name.
    pub items: Vec<Feed>,
}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/feeds`
pub(crate) struct FeedsList;

impl Operation for FeedsList {
    type Input = FeedsInProject;
    type Output = FeedList;
    const ID: &'static str = "feeds.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/feeds";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "List the project's feeds";
    const TAGS: &'static [&'static str] = &["feeds"];

    async fn call(&self, cx: OpCtx, _input: FeedsInProject) -> Result<FeedList, ApiError> {
        let rows = store::list_feeds(cx.platform().db().read(), cx.project_scope()?).await?;
        let base = public_url(&cx);
        Ok(FeedList { items: rows.into_iter().map(|row| Feed::new(row, base)).collect() })
    }
}

/// The input of the operations that name one feed.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[expect(clippy::struct_field_names, reason = "the fields are path params")]
pub(crate) struct FeedPath {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The feed.
    pub feed_id: FeedId,
}

impl Validate for FeedPath {}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}`
pub(crate) struct FeedsGet;

impl Operation for FeedsGet {
    type Input = FeedPath;
    type Output = Feed;
    const ID: &'static str = "feeds.get";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "Get a feed with its verifier and ingest URL";
    const TAGS: &'static [&'static str] = &["feeds"];

    async fn call(&self, cx: OpCtx, input: FeedPath) -> Result<Feed, ApiError> {
        let row = store::get_feed(cx.platform().db().read(), cx.project_scope()?, input.feed_id)
            .await?
            .ok_or(ApiError::NotFound)?;
        Ok(Feed::new(row, public_url(&cx)))
    }
}

/// The input of `feeds.create`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateFeed {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// A display name, 1 to 120 characters.
    pub name: String,
    /// How to verify deliveries: `{"preset": "github", "secrets": [names]}`
    /// or a full config. A preset also sets `event_id_from`.
    pub verifier: VerifierInput,
    /// Whether the ingest URL accepts deliveries. On when left out.
    pub enabled: Option<bool>,
    /// The largest accepted body in bytes, 1 to 8388608. 1 MiB when left out.
    pub max_body_bytes: Option<i64>,
    /// Delete events older than this many days, 1 to 365. Events stay when
    /// left out.
    pub retention_days: Option<i64>,
    /// Keep only the newest this many events, 1 to 1000000. All stay when
    /// left out.
    pub retention_count: Option<i64>,
    /// Where the sender puts its own event ID, to drop repeated deliveries.
    /// Overrides what a preset says.
    pub event_id_from: Option<EventIdSource>,
}

impl Validate for CreateFeed {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        check_name(&mut errors, "name", &self.name);
        self.verifier.check(&mut errors, "verifier");
        if let Some(bytes) = self.max_body_bytes {
            check_max_body_bytes(&mut errors, "max_body_bytes", bytes);
        }
        if let Some(days) = self.retention_days {
            check_retention_days(&mut errors, "retention_days", days);
        }
        if let Some(count) = self.retention_count {
            check_retention_count(&mut errors, "retention_count", count);
        }
        check_event_id_from(&mut errors, self.event_id_from.as_ref());
        errors.into_result()
    }
}

/// `POST /workspaces/{workspace_id}/projects/{project_id}/feeds`
pub(crate) struct FeedsCreate;

impl Operation for FeedsCreate {
    type Input = CreateFeed;
    type Output = Feed;
    const ID: &'static str = "feeds.create";
    const METHOD: Method = Method::Post;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/feeds";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Create a feed";
    const SUCCESS: Success = Success::Created;
    const TAGS: &'static [&'static str] = &["feeds"];

    async fn call(&self, cx: OpCtx, input: CreateFeed) -> Result<Feed, ApiError> {
        let scope = cx.project_scope()?;
        let Expanded { verifier, event_id_from: preset_id } = input.verifier.expand();
        let event_id_from = input.event_id_from.or(preset_id);
        let public_key = new_public_key();
        let new = NewFeed {
            name: input.name.trim(),
            public_key: &public_key,
            enabled: input.enabled.unwrap_or(true),
            verifier: &verifier,
            event_id_from: event_id_from.as_ref(),
            max_body_bytes: input.max_body_bytes.unwrap_or(DEFAULT_MAX_BODY_BYTES),
            retention_days: input.retention_days,
            retention_count: input.retention_count,
        };
        let mut tx = cx.write().await?;
        let id = store::create_feed(&mut tx, scope, &new, cx.now()).await?;
        tx.commit().await?;
        let row = store::get_feed(cx.platform().db().read(), scope, id)
            .await?
            .ok_or(ApiError::NotFound)?;
        Ok(Feed::new(row, public_url(&cx)))
    }
}

/// The input of `feeds.update`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UpdateFeed {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The feed.
    pub feed_id: FeedId,
    /// A new display name, 1 to 120 characters.
    pub name: Option<String>,
    /// Turns the ingest URL on or off.
    pub enabled: Option<bool>,
    /// A new verifier; see `feeds.create`. A preset also sets
    /// `event_id_from`.
    pub verifier: Option<VerifierInput>,
    /// A new body size limit in bytes, 1 to 8388608.
    pub max_body_bytes: Option<i64>,
    /// A new retention in days, 1 to 365. `null` keeps events however old.
    #[serde(default, deserialize_with = "nullable")]
    #[expect(clippy::option_option, reason = "a PATCH tells a missing field from a null one")]
    pub retention_days: Option<Option<i64>>,
    /// A new retention in events, 1 to 1000000. `null` keeps all events.
    #[serde(default, deserialize_with = "nullable")]
    #[expect(clippy::option_option, reason = "a PATCH tells a missing field from a null one")]
    pub retention_count: Option<Option<i64>>,
    /// Where the sender puts its own event ID. Overrides what a preset says.
    /// `null` clears it, so the feed stores every delivery.
    #[serde(default, deserialize_with = "nullable")]
    #[expect(clippy::option_option, reason = "a PATCH tells a missing field from a null one")]
    pub event_id_from: Option<Option<EventIdSource>>,
}

impl Validate for UpdateFeed {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if let Some(name) = &self.name {
            check_name(&mut errors, "name", name);
        }
        if let Some(verifier) = &self.verifier {
            verifier.check(&mut errors, "verifier");
        }
        if let Some(bytes) = self.max_body_bytes {
            check_max_body_bytes(&mut errors, "max_body_bytes", bytes);
        }
        if let Some(Some(days)) = self.retention_days {
            check_retention_days(&mut errors, "retention_days", days);
        }
        if let Some(Some(count)) = self.retention_count {
            check_retention_count(&mut errors, "retention_count", count);
        }
        check_event_id_from(&mut errors, self.event_id_from.as_ref().and_then(Option::as_ref));
        errors.into_result()
    }
}

fn apply(row: &mut FeedRow, input: UpdateFeed) {
    if let Some(name) = input.name {
        name.trim().clone_into(&mut row.name);
    }
    if let Some(enabled) = input.enabled {
        row.enabled = enabled;
    }
    if let Some(bytes) = input.max_body_bytes {
        row.max_body_bytes = bytes;
    }
    if let Some(days) = input.retention_days {
        row.retention_days = days;
    }
    if let Some(count) = input.retention_count {
        row.retention_count = count;
    }
    let preset_id = input.verifier.map(|verifier| {
        let Expanded { verifier, event_id_from } = verifier.expand();
        row.verifier = verifier;
        event_id_from
    });
    match (input.event_id_from, preset_id.flatten()) {
        (Some(named), _) => row.event_id_from = named,
        (None, Some(from_preset)) => row.event_id_from = Some(from_preset),
        (None, None) => {}
    }
}

/// `PATCH /workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}`
pub(crate) struct FeedsUpdate;

impl Operation for FeedsUpdate {
    type Input = UpdateFeed;
    type Output = Feed;
    const ID: &'static str = "feeds.update";
    const METHOD: Method = Method::Patch;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Change a feed";
    const TAGS: &'static [&'static str] = &["feeds"];

    async fn call(&self, cx: OpCtx, input: UpdateFeed) -> Result<Feed, ApiError> {
        let scope: &ProjectScope = cx.project_scope()?;
        let feed_id = input.feed_id;
        let mut tx = cx.write().await?;
        let mut row = store::get_feed(&mut *tx, scope, feed_id).await?.ok_or(ApiError::NotFound)?;
        apply(&mut row, input);
        let now = cx.now();
        if !store::save_feed(&mut tx, scope, &row, now).await? {
            return Err(ApiError::NotFound);
        }
        tx.commit().await?;
        row.updated_at = now;
        Ok(Feed::new(row, public_url(&cx)))
    }
}

/// `DELETE /workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}`
pub(crate) struct FeedsDelete;

impl Operation for FeedsDelete {
    type Input = FeedPath;
    type Output = NoContent;
    const ID: &'static str = "feeds.delete";
    const METHOD: Method = Method::Delete;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Delete a feed with its events and scripts";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["feeds"];

    async fn call(&self, cx: OpCtx, input: FeedPath) -> Result<NoContent, ApiError> {
        let scope = cx.project_scope()?;
        let mut tx = cx.write().await?;
        if !store::delete_feed(&mut tx, scope, input.feed_id).await? {
            return Err(ApiError::NotFound);
        }
        let feed_id = input.feed_id.to_string();
        cx.platform().hook_target_deleted(&mut tx, &crate::hooks::FEED, scope, &feed_id).await?;
        tx.commit().await?;
        Ok(NoContent)
    }
}

/// `POST /workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/rotate-key`
pub(crate) struct FeedsRotateKey;

impl Operation for FeedsRotateKey {
    type Input = FeedPath;
    type Output = Feed;
    const ID: &'static str = "feeds.rotate_key";
    const METHOD: Method = Method::Post;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/feeds/{feed_id}/rotate-key";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Give a feed a new ingest URL; the old one answers 404 at once";
    const TAGS: &'static [&'static str] = &["feeds"];

    async fn call(&self, cx: OpCtx, input: FeedPath) -> Result<Feed, ApiError> {
        let scope = cx.project_scope()?;
        let new_key = new_public_key();
        let now = cx.now();
        let mut tx = cx.write().await?;
        if !store::rotate_key(&mut tx, scope, input.feed_id, &new_key, now).await? {
            return Err(ApiError::NotFound);
        }
        let row =
            store::get_feed(&mut *tx, scope, input.feed_id).await?.ok_or(ApiError::NotFound)?;
        tx.commit().await?;
        Ok(Feed::new(row, public_url(&cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Verifier;

    fn row() -> FeedRow {
        FeedRow {
            id: FeedId::new(),
            name: "old".to_owned(),
            public_key: "k".to_owned(),
            enabled: true,
            verifier: Verifier::None,
            event_id_from: Some(EventIdSource::Pointer("/id".to_owned())),
            max_body_bytes: 10,
            retention_days: Some(7),
            retention_count: None,
            key_rotated_at: None,
            created_at: bizkit_core::time::UnixMillis(0),
            updated_at: bizkit_core::time::UnixMillis(0),
        }
    }

    fn patch(body: serde_json::Value) -> UpdateFeed {
        let mut object = body;
        object["workspace_id"] = WorkspaceId::new().to_string().into();
        object["project_id"] = ProjectId::new().to_string().into();
        object["feed_id"] = FeedId::new().to_string().into();
        serde_json::from_value(object).unwrap()
    }

    #[test]
    fn a_patch_changes_only_what_it_names() {
        let mut feed = row();
        apply(&mut feed, patch(serde_json::json!({ "name": " new ", "enabled": false })));
        assert_eq!(feed.name, "new");
        assert!(!feed.enabled);
        assert_eq!(feed.max_body_bytes, 10, "untouched");
        assert!(feed.event_id_from.is_some(), "untouched");
    }

    #[test]
    fn retention_changes_clears_or_stays() {
        let mut feed = row();
        apply(&mut feed, patch(serde_json::json!({ "retention_count": 50 })));
        assert_eq!((feed.retention_days, feed.retention_count), (Some(7), Some(50)), "set one");
        apply(&mut feed, patch(serde_json::json!({ "retention_days": null })));
        assert_eq!((feed.retention_days, feed.retention_count), (None, Some(50)), "null clears");
    }

    #[test]
    fn a_preset_sets_the_event_id_source_unless_the_patch_names_one() {
        let preset = serde_json::json!({ "preset": "github", "secrets": ["A"] });
        let mut feed = row();
        apply(&mut feed, patch(serde_json::json!({ "verifier": preset })));
        assert_eq!(
            feed.event_id_from,
            Some(EventIdSource::Header("X-GitHub-Delivery".to_owned())),
            "from the preset"
        );
        let mut named = row();
        apply(
            &mut named,
            patch(serde_json::json!({
                "verifier": preset, "event_id_from": { "header": "X-Mine" },
            })),
        );
        assert_eq!(named.event_id_from, Some(EventIdSource::Header("X-Mine".to_owned())), "named");
    }

    #[test]
    fn a_null_event_id_source_clears_it_even_with_a_preset() {
        let mut feed = row();
        apply(&mut feed, patch(serde_json::json!({ "event_id_from": null })));
        assert_eq!(feed.event_id_from, None, "cleared");
        let preset = serde_json::json!({ "preset": "github", "secrets": ["A"] });
        let mut with_preset = row();
        apply(
            &mut with_preset,
            patch(serde_json::json!({ "verifier": preset, "event_id_from": null })),
        );
        assert_eq!(with_preset.event_id_from, None, "null wins over the preset");
    }
}
