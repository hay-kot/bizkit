//! Emailed sign-in keys: one row per mail sent by `/auth/email/start`.

use sqlx::SqliteConnection;

use crate::time::UnixMillis;

/// A key's code stops matching after this many wrong codes for its address.
/// The key itself stays, so its link keeps working until it expires.
const MAX_ATTEMPTS: i64 = 5;

/// What `insert` stores. The token and the code never reach the database,
/// only their hashes.
#[derive(Debug)]
pub(crate) struct NewKey<'a> {
    pub(crate) token_hash: &'a str,
    pub(crate) code_hash: &'a str,
    pub(crate) browser_hash: &'a str,
    pub(crate) email: &'a str,
    pub(crate) next: &'a str,
    pub(crate) expires_at: UnixMillis,
}

/// What a redeemed key gives back.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Redeemed {
    pub(crate) email: String,
    pub(crate) next: String,
}

/// The result of a typed code.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CodeOutcome {
    Redeemed(Redeemed),
    /// Live keys exist for the address and none has this code. Each one
    /// counted an attempt.
    Wrong,
    /// No live key for the address.
    Missing,
}

pub(crate) async fn insert(
    conn: &mut SqliteConnection,
    key: &NewKey<'_>,
    now: UnixMillis,
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO email_sign_ins
             (token_hash, code_hash, browser_hash, email, next, attempts, created_at, expires_at)
         VALUES (?, ?, ?, ?, ?, 0, ?, ?)",
        key.token_hash,
        key.code_hash,
        key.browser_hash,
        key.email,
        key.next,
        now,
        key.expires_at
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Deletes and returns the key for a link, when it belongs to this browser
/// and has not expired. A key opened from another browser stays, so its code
/// still works.
pub(crate) async fn take_by_token(
    conn: &mut SqliteConnection,
    token_hash: &str,
    browser_hash: &str,
    now: UnixMillis,
) -> sqlx::Result<Option<Redeemed>> {
    let row = sqlx::query!(
        "DELETE FROM email_sign_ins
         WHERE token_hash = ? AND browser_hash = ? AND expires_at > ?
         RETURNING email, next",
        token_hash,
        browser_hash,
        now
    )
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|row| Redeemed { email: row.email, next: row.next }))
}

/// Redeems a typed code. A person may hold several live keys for one
/// address, so the code is checked against all of them. A key whose code
/// has missed [`MAX_ATTEMPTS`] times no longer matches. A miss adds one
/// attempt to every live key of the address and deletes nothing: a stranger
/// who types wrong codes must not remove the owner's keys or links.
pub(crate) async fn take_by_code(
    conn: &mut SqliteConnection,
    email: &str,
    code_hash: &str,
    now: UnixMillis,
) -> sqlx::Result<CodeOutcome> {
    let hit = sqlx::query!(
        "DELETE FROM email_sign_ins
         WHERE email = ? AND code_hash = ? AND expires_at > ? AND attempts < ?
         RETURNING email, next",
        email,
        code_hash,
        now,
        MAX_ATTEMPTS
    )
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(row) = hit {
        return Ok(CodeOutcome::Redeemed(Redeemed { email: row.email, next: row.next }));
    }
    let live = sqlx::query!(
        "UPDATE email_sign_ins SET attempts = attempts + 1 WHERE email = ? AND expires_at > ?",
        email,
        now
    )
    .execute(conn)
    .await?
    .rows_affected();
    Ok(if live == 0 { CodeOutcome::Missing } else { CodeOutcome::Wrong })
}

/// Deletes every expired key.
pub(crate) async fn sweep(conn: &mut SqliteConnection, now: UnixMillis) -> sqlx::Result<()> {
    sqlx::query!("DELETE FROM email_sign_ins WHERE expires_at <= ?", now).execute(conn).await?;
    Ok(())
}
