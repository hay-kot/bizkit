//! The module definition.

use std::time::Duration;

use bizkit_core::{Module, ModuleContext};
use sqlx::migrate::Migrator;
use utoipa::OpenApi as _;

use crate::cleanup::ChallengeCleanup;
use crate::download::{DownloadDocs, router as download_router};
use crate::events::SubmissionCreated;
use crate::hooks::{FORM, FormResolver, PRE_VALIDATE, SUBMISSION_CREATED, SubmissionSource};
use crate::ops;
use crate::public::{FormKeys, IngestDocs, router};

/// The feature name, as workspaces toggle it.
pub(crate) const FEATURE: &str = "forms";

pub(crate) const TABLES: [&str; 3] = ["forms", "form_submissions", "form_used_challenges"];

/// Forms: stores them and their submissions, takes public posts and lets
/// scripts react.
#[derive(Debug, Clone, Copy, Default)]
pub struct FormsModule;

impl FormsModule {
    /// The module. Add it to the app's module list before the scripts
    /// module, whose hook runner serves its points.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl Module for FormsModule {
    fn name(&self) -> &'static str {
        FEATURE
    }

    fn describe(&self) -> &'static str {
        "Collect submissions from static pages through a public endpoint; off, the endpoint answers 404"
    }

    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }

    fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
        cx.tenant_tables(&TABLES)?;
        ops::register(cx)?;
        cx.periodic("forms.challenge_cleanup", Duration::from_mins(10), ChallengeCleanup)?;
        cx.routes(download_router(), DownloadDocs::openapi())?;
        cx.public_routes("/f", router(), FormKeys, IngestDocs::openapi())?;
        cx.hook_target_kind(&FORM, FormResolver)?;
        cx.sync_hook(PRE_VALIDATE)?;
        cx.async_hook::<SubmissionCreated, _>(SUBMISSION_CREATED, SubmissionSource)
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

    use super::*;

    #[test]
    fn queries_on_forms_tables_filter_on_workspace_id() {
        let report = assert_tenancy(Path::new(env!("CARGO_MANIFEST_DIR")), &TABLES);
        assert!(report.checked >= 10, "the lint saw {} queries", report.checked);
        assert_eq!(
            report.exceptions.len(),
            2,
            "only the public key lookup and the cleanup are unscoped"
        );
    }

    #[test]
    fn domain_code_does_not_use_sqlx_or_axum() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/domain");
        let mut files = vec![dir.with_extension("rs")];
        files.extend(std::fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().path()));
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            for banned in ["sqlx", "axum"] {
                assert!(!text.contains(banned), "{} mentions {banned}", file.display());
            }
        }
    }
}
