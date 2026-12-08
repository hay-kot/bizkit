//! User rows.

use sqlx::SqliteConnection;

use super::identity::Identity;
use crate::ids::UserId;
use crate::time::UnixMillis;

/// Creates the user for a Google account, or refreshes the one that exists:
/// email, name, picture and `hd` follow Google on every sign-in. Users are
/// keyed by `sub`, which never changes, so a renamed address stays one user.
pub(crate) async fn upsert(
    conn: &mut SqliteConnection,
    identity: &Identity,
    hd: &str,
    now: UnixMillis,
) -> sqlx::Result<UserId> {
    let id = UserId::new();
    let name = identity.name.as_deref().unwrap_or(&identity.email);
    let row = sqlx::query!(
        r#"INSERT INTO users (id, google_sub, email, name, picture_url, hd, created_at, last_sign_in_at)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?)
           ON CONFLICT (google_sub) DO UPDATE SET
             email = excluded.email, name = excluded.name, picture_url = excluded.picture_url,
             hd = excluded.hd, last_sign_in_at = excluded.last_sign_in_at
           RETURNING id AS "id: UserId""#,
        id,
        identity.sub,
        identity.email,
        name,
        identity.picture,
        hd,
        now,
        now
    )
    .fetch_one(conn)
    .await?;
    Ok(row.id)
}
