//! What modules see while they seed: the team the core rows made, and a
//! place to hand work to modules that seed later.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

use super::TeamManifest;
use crate::db::ProjectScope;
use crate::time::UnixMillis;

/// A script a module asks the scripts module to create.
#[derive(Debug, Clone)]
pub struct ScriptRequest {
    /// The owner's target kind, such as `forms.form`.
    pub target_kind: String,
    /// The owner's ID.
    pub target_id: String,
    /// The hook point, such as `forms.submission_created`.
    pub hook: String,
    /// The display name.
    pub name: String,
    /// The JavaScript module. Seeded scripts read no secrets, so their
    /// source holds everything they need.
    pub source: String,
}

/// The state one seeding run passes from module to module, in module order.
///
/// Scripts belong to a form or a feed, so the scripts module must come after
/// the modules that request scripts. It takes the queue with
/// [`Seed::take_scripts`].
#[derive(Debug)]
pub struct Seed {
    manifest: TeamManifest,
    base_url: String,
    now: UnixMillis,
    sections: BTreeMap<String, Value>,
    scripts: Vec<ScriptRequest>,
}

impl Seed {
    pub(super) const fn new(manifest: TeamManifest, base_url: String, now: UnixMillis) -> Self {
        Self { manifest, base_url, now, sections: BTreeMap::new(), scripts: Vec::new() }
    }

    /// The rows core seeded.
    #[must_use]
    pub const fn team(&self) -> &TeamManifest {
        &self.manifest
    }

    /// The scope of the seeded project.
    #[must_use]
    pub const fn project_scope(&self) -> ProjectScope {
        ProjectScope::for_tests(self.manifest.workspace.id, self.manifest.project.id)
    }

    /// The server's public URL without a trailing slash, or `http://<listen>`
    /// when the config names none. Script sources use it to reach the test
    /// sink.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The time to stamp rows with.
    #[must_use]
    pub const fn now(&self) -> UnixMillis {
        self.now
    }

    /// Prints `section` under `modules.<module>` in the manifest.
    pub fn record(&mut self, module: &str, section: Value) {
        self.sections.insert(module.to_owned(), section);
    }

    /// Asks the scripts module to create a script when its turn comes.
    pub fn request_script(&mut self, request: ScriptRequest) {
        self.scripts.push(request);
    }

    /// The requested scripts, leaving the queue empty.
    pub fn take_scripts(&mut self) -> Vec<ScriptRequest> {
        std::mem::take(&mut self.scripts)
    }

    pub(super) fn finish(self) -> DemoManifest {
        DemoManifest { team: self.manifest, modules: self.sections }
    }
}

/// What `demo` created: the team, and what each module added.
#[derive(Debug, Clone, Serialize)]
pub struct DemoManifest {
    /// The core rows, printed at the top level like the `team` persona.
    #[serde(flatten)]
    pub team: TeamManifest,
    /// Each module's section, by module name.
    pub modules: BTreeMap<String, Value>,
}
