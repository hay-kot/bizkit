//! Tenancy: workspaces, their members and invites, projects, feature
//! toggles and project secrets. Each area has `domain` (rules without I/O),
//! `store` (queries) and `ops` (the operations).

pub(crate) mod features;
pub(crate) mod invites;
pub(crate) mod members;
pub(crate) mod projects;
pub(crate) mod secrets;
mod slug;
pub(crate) mod workspaces;

#[cfg(feature = "test-hooks")]
pub(crate) use self::invites::new_token as new_invite_token;
pub use self::secrets::{OpenedSecrets, ProjectSecrets, SecretValue};

use crate::module::ModuleContext;

/// Registers every tenancy operation. Core calls it from its own `register`.
pub(crate) fn register(cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
    workspaces::register(cx)?;
    features::register(cx)?;
    members::register(cx)?;
    invites::register(cx)?;
    projects::register(cx)?;
    secrets::register(cx)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::db::tenancy_lint::assert_tenancy;

    /// Core's tables that carry `workspace_id`.
    const TENANT_TABLES: [&str; 6] = [
        "memberships",
        "invites",
        "projects",
        "api_tokens",
        "project_secrets",
        "workspace_disabled_features",
    ];

    #[test]
    fn core_queries_filter_on_workspace_id_except_where_they_say_why() {
        let report = assert_tenancy(Path::new(env!("CARGO_MANIFEST_DIR")), &TENANT_TABLES);
        assert!(report.checked >= 20, "the lint saw {} queries", report.checked);
        let mut reasons: Vec<_> =
            report.exceptions.iter().map(|exception| exception.detail.as_str()).collect();
        reasons.sort_unstable();
        insta::assert_debug_snapshot!(reasons, @r#"
        [
            "a bearer secret is the only key; the workspace is read from the row",
            "a public link's token is the only key; the workspace is read from the row",
            "lists the workspaces a user belongs to, across workspaces",
        ]
        "#);
    }
}
