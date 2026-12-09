//! The module definition.

use std::sync::Arc;
use std::time::Duration;

use bizkit_core::records::RecordCaptured;
use bizkit_core::{Module, ModuleContext};
use sqlx::migrate::Migrator;
use utoipa::OpenApi as _;

use crate::events::EventReceived;
use crate::hooks::{EVENT_RECEIVED, EventSource, FEED, FeedResolver, VERIFY};
use crate::hub::Hub;
use crate::mirror::{Mirror, SourceCleanup};
use crate::public::{self, IngestDocs};
use crate::resolve::ByPublicKey;
use crate::retention::AgeRetention;
use crate::{TABLES, ops};

/// The feature name admins turn on and off per workspace.
pub(crate) const FEATURE: &str = "feeds";

/// Feeds: webhook endpoints that verify deliveries, store them as ordered
/// events and serve them to token holders.
#[derive(Debug, Clone, Copy, Default)]
pub struct FeedsModule;

impl FeedsModule {
    /// The module.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl Module for FeedsModule {
    fn name(&self) -> &'static str {
        FEATURE
    }

    fn describe(&self) -> &'static str {
        "Collect webhook deliveries into feeds that agents and scripts read; off, ingest URLs answer 404"
    }

    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }

    fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
        cx.tenant_tables(&TABLES)?;
        cx.periodic("feeds.retention", Duration::from_mins(10), AgeRetention)?;
        let hub = Arc::new(Hub::default());
        ops::register(cx, &hub)?;
        cx.subscribe::<RecordCaptured, _>(Mirror::new(Arc::clone(&hub)))?;
        cx.on_target_deleted(SourceCleanup);
        cx.public_routes("/in", public::router(hub), ByPublicKey, IngestDocs::openapi())?;
        cx.hook_target_kind(&FEED, FeedResolver)?;
        cx.sync_hook(VERIFY)?;
        cx.async_hook::<EventReceived, _>(EVENT_RECEIVED, EventSource)
    }

    #[cfg(feature = "test-hooks")]
    fn seed<'a>(
        &'a self,
        db: &'a bizkit_core::db::Db,
        seed: &'a mut bizkit_core::seed::Seed,
    ) -> futures::future::BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(crate::seed::seed(db, seed))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use bizkit_core::db::tenancy_lint::assert_tenancy;

    use crate::TABLES;

    #[test]
    fn queries_on_feeds_tables_filter_on_workspace_id() {
        let report = assert_tenancy(Path::new(env!("CARGO_MANIFEST_DIR")), &TABLES);
        assert!(report.checked >= 9, "the lint saw {} queries", report.checked);
        let reasons: Vec<_> = report.exceptions.iter().map(|found| found.detail.as_str()).collect();
        assert_eq!(
            reasons.len(),
            4,
            "only the two key lookups and the two retention queries are unscoped: {reasons:?}"
        );
    }

    #[test]
    fn domain_code_does_not_use_sqlx_or_axum() {
        fn collect(dir: &Path, files: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    collect(&path, files);
                } else {
                    files.push(path);
                }
            }
        }
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/domain");
        let mut files = vec![dir.with_extension("rs")];
        collect(&dir, &mut files);
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            for banned in ["sqlx", "axum"] {
                assert!(!text.contains(banned), "{} mentions {banned}", file.display());
            }
        }
    }
}
