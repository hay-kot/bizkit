//! Tenant scopes. Store functions take one of these instead of bare IDs, and
//! only core can make one: after an access check, from a public key lookup,
//! or (in tests) through `for_tests`.
//!
//! They serialize so events and job payloads can carry the scope they were
//! made for. Only deserialize one from a row core wrote.

use serde::{Deserialize, Serialize};

use crate::ids::{ProjectId, WorkspaceId};

/// Proof that the caller may act in one workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkspaceScope {
    workspace_id: WorkspaceId,
}

impl WorkspaceScope {
    pub(crate) const fn new(workspace_id: WorkspaceId) -> Self {
        Self { workspace_id }
    }

    /// A scope without an access check, for tests.
    #[cfg(any(test, feature = "test-hooks"))]
    #[must_use]
    pub const fn for_tests(workspace_id: WorkspaceId) -> Self {
        Self::new(workspace_id)
    }

    /// The workspace.
    #[must_use]
    pub const fn workspace_id(&self) -> WorkspaceId {
        self.workspace_id
    }
}

/// Proof that the caller may act in one project, which belongs to the
/// workspace the scope names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProjectScope {
    workspace_id: WorkspaceId,
    project_id: ProjectId,
}

impl ProjectScope {
    pub(crate) const fn new(workspace_id: WorkspaceId, project_id: ProjectId) -> Self {
        Self { workspace_id, project_id }
    }

    /// A scope without an access check, for tests.
    #[cfg(any(test, feature = "test-hooks"))]
    #[must_use]
    pub const fn for_tests(workspace_id: WorkspaceId, project_id: ProjectId) -> Self {
        Self::new(workspace_id, project_id)
    }

    /// The workspace.
    #[must_use]
    pub const fn workspace_id(&self) -> WorkspaceId {
        self.workspace_id
    }

    /// The project.
    #[must_use]
    pub const fn project_id(&self) -> ProjectId {
        self.project_id
    }

    /// The same workspace as a [`WorkspaceScope`].
    #[must_use]
    pub const fn workspace(&self) -> WorkspaceScope {
        WorkspaceScope::new(self.workspace_id)
    }
}
