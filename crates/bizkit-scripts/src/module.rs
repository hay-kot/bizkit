//! The module definition.

use bizkit_core::{Module, ModuleContext, Platform};
use futures::future::BoxFuture;
use sqlx::migrate::Migrator;

use crate::runner::{RunScript, ScriptsRunner};
use crate::{ops, runner};

/// Scripts: stores them, runs them on hook points and records the runs.
#[derive(Debug, Clone, Default)]
pub struct ScriptsModule {
    runner: ScriptsRunner,
}

impl ScriptsModule {
    /// The module. Add it to the app's module list after the modules whose
    /// hook points it should run on.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl Module for ScriptsModule {
    fn name(&self) -> &'static str {
        runner::FEATURE
    }

    fn describe(&self) -> &'static str {
        "Run your own JavaScript when forms and feeds do something; off, no script runs"
    }

    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }

    fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
        cx.tenant_tables(&["scripts", "script_runs"])?;
        ops::register(cx, &self.runner)?;
        cx.job::<RunScript, _>(self.runner.clone())?;
        cx.hook_runner(self.runner.clone())
    }

    fn startup<'a>(&'a self, platform: &'a Platform) -> BoxFuture<'a, anyhow::Result<()>> {
        self.runner.start(platform);
        Box::pin(std::future::ready(Ok(())))
    }

    #[cfg(feature = "test-hooks")]
    fn seed<'a>(
        &'a self,
        db: &'a bizkit_core::db::Db,
        seed: &'a mut bizkit_core::seed::Seed,
    ) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(crate::seed::seed(db, seed))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use bizkit_core::db::tenancy_lint::assert_tenancy;

    #[test]
    fn queries_on_scripts_tables_filter_on_workspace_id() {
        let report =
            assert_tenancy(Path::new(env!("CARGO_MANIFEST_DIR")), &["scripts", "script_runs"]);
        assert!(report.checked >= 12, "the lint saw {} queries", report.checked);
        assert!(report.exceptions.is_empty(), "no query is unscoped on purpose");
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
