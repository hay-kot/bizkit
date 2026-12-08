//! Sign-in attempts in flight: one row per `/auth/google/start`.

use std::time::Duration;

use sqlx::SqliteConnection;

use crate::time::UnixMillis;

/// A sign-in attempt lives this long.
pub(crate) const TTL: Duration = Duration::from_mins(10);

/// What the callback needs back from the start request.
#[derive(Debug)]
pub(crate) struct Flow {
    pub(crate) nonce: String,
    pub(crate) pkce_verifier: String,
    pub(crate) next: String,
}

/// What `insert` stores. The state itself never reaches the database.
#[derive(Debug)]
pub(crate) struct NewFlow<'a> {
    pub(crate) state_hash: &'a str,
    pub(crate) nonce: &'a str,
    pub(crate) pkce_verifier: &'a str,
    pub(crate) next: &'a str,
}

pub(crate) async fn insert(
    conn: &mut SqliteConnection,
    flow: &NewFlow<'_>,
    now: UnixMillis,
) -> sqlx::Result<()> {
    let expires_at = now.plus(TTL);
    sqlx::query!(
        "INSERT INTO auth_flows (state_hash, nonce, pkce_verifier, next, expires_at)
         VALUES (?, ?, ?, ?, ?)",
        flow.state_hash,
        flow.nonce,
        flow.pkce_verifier,
        flow.next,
        expires_at
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Deletes and returns the attempt for `state_hash`, if it exists and has not
/// expired. A second call finds nothing, so a replayed callback fails.
pub(crate) async fn take(
    conn: &mut SqliteConnection,
    state_hash: &str,
    now: UnixMillis,
) -> sqlx::Result<Option<Flow>> {
    let row = sqlx::query!(
        r#"DELETE FROM auth_flows WHERE state_hash = ?
           RETURNING nonce, pkce_verifier, next, expires_at AS "expires_at: UnixMillis""#,
        state_hash
    )
    .fetch_optional(conn)
    .await?;
    Ok(row.filter(|row| row.expires_at > now).map(|row| Flow {
        nonce: row.nonce,
        pkce_verifier: row.pkce_verifier,
        next: row.next,
    }))
}

/// Deletes every expired attempt. There is no periodic job yet, so sign-in
/// calls this.
pub(crate) async fn sweep(conn: &mut SqliteConnection, now: UnixMillis) -> sqlx::Result<()> {
    sqlx::query!("DELETE FROM auth_flows WHERE expires_at <= ?", now).execute(conn).await?;
    Ok(())
}
