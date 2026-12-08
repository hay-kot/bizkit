//! Sessions: the policy for how long they live, and their rows.

use std::time::Duration;

use sqlx::SqliteConnection;

use super::secret::{hash_secret, random_secret};
use crate::db::Db;
use crate::ids::{SessionId, UserId};
use crate::time::UnixMillis;

/// A session lasts this long after its last use...
pub(super) const SLIDING_TTL: Duration = Duration::from_hours(30 * 24);

/// ...and never more than this long after sign-in.
pub(super) const MAX_AGE: Duration = Duration::from_hours(90 * 24);

/// `last_seen_at` and the expiry move at most this often, so a busy session
/// does not turn every request into a write.
pub(super) const TOUCH_EVERY: Duration = Duration::from_hours(1);

/// When a session created at `created` that is used at `now` expires.
#[must_use]
pub(super) fn slid_expiry(created: UnixMillis, now: UnixMillis) -> UnixMillis {
    now.plus(SLIDING_TTL).min(created.plus(MAX_AGE))
}

/// True while the session may be used.
#[must_use]
pub(super) fn is_live(created: UnixMillis, expires: UnixMillis, now: UnixMillis) -> bool {
    now < expires && now < created.plus(MAX_AGE)
}

/// True when the session has not been touched for an hour.
#[must_use]
pub(super) fn needs_touch(last_seen: UnixMillis, now: UnixMillis) -> bool {
    now.0.saturating_sub(last_seen.0) >= i64::try_from(TOUCH_EVERY.as_millis()).unwrap_or(i64::MAX)
}

/// A session just made: the ID and the secret for the cookie.
#[derive(Debug)]
pub(crate) struct NewSession {
    pub(crate) secret: String,
    pub(crate) expires_at: UnixMillis,
}

/// Inserts a session for `user_id`. The database keeps only the SHA-256 of
/// the secret.
pub(crate) async fn create(
    conn: &mut SqliteConnection,
    user_id: UserId,
    user_agent: Option<&str>,
    now: UnixMillis,
) -> sqlx::Result<NewSession> {
    let id = SessionId::new();
    let secret = random_secret();
    let hash = hash_secret(&secret);
    let expires_at = now.plus(SLIDING_TTL);
    sqlx::query!(
        "INSERT INTO sessions (id, user_id, token_hash, created_at, expires_at, last_seen_at, user_agent)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
        id,
        user_id,
        hash,
        now,
        expires_at,
        now,
        user_agent
    )
    .execute(conn)
    .await?;
    Ok(NewSession { secret, expires_at })
}

/// A session that is still live.
#[derive(Debug)]
pub(crate) struct Resolved {
    pub(crate) id: SessionId,
    pub(crate) user_id: UserId,
    pub(crate) email: String,
    /// Seconds the cookie should now live, when the session just slid.
    pub(crate) refreshed_max_age: Option<i64>,
}

/// Finds the live session for a cookie `secret`, and slides it when it was
/// last touched over an hour ago. A failed touch is logged and does not fail
/// the request.
pub(crate) async fn resolve(
    db: &Db,
    secret: &str,
    now: UnixMillis,
) -> sqlx::Result<Option<Resolved>> {
    let hash = hash_secret(secret);
    let Some(row) = sqlx::query!(
        r#"SELECT s.id AS "id: SessionId", s.user_id AS "user_id: UserId",
                  s.created_at AS "created_at: UnixMillis", s.expires_at AS "expires_at: UnixMillis",
                  s.last_seen_at AS "last_seen_at: UnixMillis", u.email
           FROM sessions s JOIN users u ON u.id = s.user_id
           WHERE s.token_hash = ?"#,
        hash
    )
    .fetch_optional(db.read())
    .await?
    else {
        return Ok(None);
    };
    if !is_live(row.created_at, row.expires_at, now) {
        return Ok(None);
    }
    let mut refreshed_max_age = None;
    if needs_touch(row.last_seen_at, now) {
        let expires_at = slid_expiry(row.created_at, now);
        match touch(db, row.id, now, expires_at).await {
            Ok(()) => refreshed_max_age = Some((expires_at.0 - now.0) / 1000),
            Err(err) => tracing::warn!(error = format!("{err:#}"), "touching a session"),
        }
    }
    Ok(Some(Resolved { id: row.id, user_id: row.user_id, email: row.email, refreshed_max_age }))
}

async fn touch(
    db: &Db,
    id: SessionId,
    now: UnixMillis,
    expires_at: UnixMillis,
) -> anyhow::Result<()> {
    let mut tx = db.write().await?;
    sqlx::query!(
        "UPDATE sessions SET last_seen_at = ?, expires_at = ? WHERE id = ?",
        now,
        expires_at,
        id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// A row of `me.sessions.list`.
#[derive(Debug)]
pub(crate) struct SessionRow {
    pub(crate) id: SessionId,
    pub(crate) created_at: UnixMillis,
    pub(crate) expires_at: UnixMillis,
    pub(crate) last_seen_at: UnixMillis,
    pub(crate) user_agent: Option<String>,
}

/// The user's live sessions, newest first.
pub(crate) async fn list(
    db: &Db,
    user_id: UserId,
    now: UnixMillis,
) -> sqlx::Result<Vec<SessionRow>> {
    sqlx::query_as!(
        SessionRow,
        r#"SELECT id AS "id: SessionId", created_at AS "created_at: UnixMillis",
                  expires_at AS "expires_at: UnixMillis", last_seen_at AS "last_seen_at: UnixMillis",
                  user_agent
           FROM sessions WHERE user_id = ? AND expires_at > ?
           ORDER BY created_at DESC, id DESC"#,
        user_id,
        now
    )
    .fetch_all(db.read())
    .await
}

/// Deletes one of the user's sessions. False when the user has no such session.
pub(crate) async fn delete(
    conn: &mut SqliteConnection,
    user_id: UserId,
    id: SessionId,
) -> sqlx::Result<bool> {
    let done = sqlx::query!("DELETE FROM sessions WHERE id = ? AND user_id = ?", id, user_id)
        .execute(conn)
        .await?;
    Ok(done.rows_affected() > 0)
}

/// Deletes every expired session. There is no periodic job yet, so sign-in
/// calls this.
pub(crate) async fn sweep(conn: &mut SqliteConnection, now: UnixMillis) -> sqlx::Result<()> {
    sqlx::query!("DELETE FROM sessions WHERE expires_at <= ?", now).execute(conn).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAYS: i64 = 24 * 60 * 60 * 1000;

    #[test]
    fn expiry_slides_but_never_past_the_cap() {
        let created = UnixMillis(0);
        assert_eq!(slid_expiry(created, UnixMillis(0)), UnixMillis(30 * DAYS), "fresh");
        assert_eq!(slid_expiry(created, UnixMillis(20 * DAYS)), UnixMillis(50 * DAYS), "slides");
        assert_eq!(slid_expiry(created, UnixMillis(80 * DAYS)), UnixMillis(90 * DAYS), "capped");
    }

    #[test]
    fn liveness_checks_expiry_and_the_cap() {
        let created = UnixMillis(0);
        assert!(is_live(created, UnixMillis(30 * DAYS), UnixMillis(DAYS)), "inside");
        assert!(!is_live(created, UnixMillis(30 * DAYS), UnixMillis(30 * DAYS)), "expired");
        assert!(!is_live(created, UnixMillis(100 * DAYS), UnixMillis(90 * DAYS)), "past the cap");
    }

    #[test]
    fn touches_are_hourly() {
        assert!(!needs_touch(UnixMillis(0), UnixMillis(59 * 60 * 1000)), "59 minutes");
        assert!(needs_touch(UnixMillis(0), UnixMillis(60 * 60 * 1000)), "an hour");
    }
}
