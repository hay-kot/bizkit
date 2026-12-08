//! Disabled-feature rows. No row means on.

use std::collections::BTreeSet;

use sqlx::SqliteConnection;

use crate::db::{Db, WorkspaceScope};

pub(super) async fn disabled(db: &Db, scope: &WorkspaceScope) -> sqlx::Result<BTreeSet<String>> {
    let id = scope.workspace_id();
    let rows = sqlx::query_scalar!(
        "SELECT feature FROM workspace_disabled_features WHERE workspace_id = ?",
        id
    )
    .fetch_all(db.read())
    .await?;
    Ok(rows.into_iter().collect())
}

pub(super) async fn set(
    conn: &mut SqliteConnection,
    scope: &WorkspaceScope,
    feature: &str,
    enabled: bool,
) -> sqlx::Result<()> {
    let id = scope.workspace_id();
    if enabled {
        sqlx::query!(
            "DELETE FROM workspace_disabled_features WHERE workspace_id = ? AND feature = ?",
            id,
            feature
        )
        .execute(conn)
        .await?;
    } else {
        sqlx::query!(
            "INSERT OR IGNORE INTO workspace_disabled_features (workspace_id, feature) VALUES (?, ?)",
            id,
            feature
        )
        .execute(conn)
        .await?;
    }
    Ok(())
}
