//! Resolvers that turn a key into the feed's workspace and project.

use bizkit_core::{Platform, PublicResolver, PublicTarget};
use futures::future::BoxFuture;

use crate::domain::FeedId;
use crate::store;

/// The key in an ingest URL.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ByPublicKey;

impl PublicResolver for ByPublicKey {
    fn resolve<'a>(
        &'a self,
        platform: &'a Platform,
        key: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<Option<PublicTarget>>> {
        Box::pin(async move {
            let found = store::find_by_public_key(platform.db().read(), key).await?;
            Ok(found.map(|(workspace_id, project_id, feed_id)| PublicTarget {
                workspace_id,
                project_id,
                entity_id: feed_id.to_string(),
            }))
        })
    }
}

/// A feed ID, for the alias route that names the feed and nothing else.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FeedById;

impl PublicResolver for FeedById {
    fn resolve<'a>(
        &'a self,
        platform: &'a Platform,
        key: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<Option<PublicTarget>>> {
        Box::pin(async move {
            let Ok(feed_id) = key.parse::<FeedId>() else { return Ok(None) };
            let found = store::find_by_id(platform.db().read(), feed_id).await?;
            Ok(found.map(|(workspace_id, project_id)| PublicTarget {
                workspace_id,
                project_id,
                entity_id: key.to_owned(),
            }))
        })
    }
}
