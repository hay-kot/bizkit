//! User rows.

use sqlx::SqliteConnection;

use super::identity::Identity;
use crate::ids::UserId;
use crate::time::UnixMillis;

/// A Google sign-in that cannot map to one user row.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LinkError {
    /// The email belongs to a user who is tied to a different Google account.
    #[error("email {email} belongs to a user with another Google account")]
    EmailTaken {
        /// The contested address.
        email: String,
    },
    /// The database failed.
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

/// Finds or creates the user for a Google account and refreshes the profile:
/// email, name, picture and `hd` follow Google on every sign-in.
///
/// The `sub` never changes, so it wins: a renamed address stays one user. With
/// an unknown `sub`, a user who has this email and no Google account (one who
/// signed in by email) gets the `sub` attached. A user with this email and a
/// different `sub`, or a rename onto an email another user holds, is
/// [`LinkError::EmailTaken`]. `identity.email` must be lowercase.
pub(crate) async fn upsert_google(
    conn: &mut SqliteConnection,
    identity: &Identity,
    hd: &str,
    now: UnixMillis,
) -> Result<UserId, LinkError> {
    let by_sub = sqlx::query_scalar!(
        r#"SELECT id AS "id: UserId" FROM users WHERE google_sub = ?"#,
        identity.sub
    )
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(id) = by_sub {
        refresh(conn, id, identity, hd, now).await?;
        return Ok(id);
    }
    let by_email = sqlx::query!(
        r#"SELECT id AS "id: UserId", google_sub FROM users WHERE email = ?"#,
        identity.email
    )
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(row) = by_email {
        if row.google_sub.is_some() {
            return Err(LinkError::EmailTaken { email: identity.email.clone() });
        }
        refresh(conn, row.id, identity, hd, now).await?;
        return Ok(row.id);
    }
    let id = UserId::new();
    let name = identity.name.as_deref().unwrap_or(&identity.email);
    sqlx::query!(
        "INSERT INTO users (id, google_sub, email, name, picture_url, hd, created_at, last_sign_in_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        identity.sub,
        identity.email,
        name,
        identity.picture,
        hd,
        now,
        now
    )
    .execute(conn)
    .await?;
    Ok(id)
}

/// Writes Google's view of the user. The single writer connection makes the
/// email check race-free.
async fn refresh(
    conn: &mut SqliteConnection,
    id: UserId,
    identity: &Identity,
    hd: &str,
    now: UnixMillis,
) -> Result<(), LinkError> {
    let clash = sqlx::query_scalar!(
        "SELECT count(*) FROM users WHERE email = ? AND id <> ?",
        identity.email,
        id
    )
    .fetch_one(&mut *conn)
    .await?;
    if clash > 0 {
        return Err(LinkError::EmailTaken { email: identity.email.clone() });
    }
    let name = identity.name.as_deref().unwrap_or(&identity.email);
    sqlx::query!(
        "UPDATE users SET google_sub = ?, email = ?, name = ?, picture_url = ?, hd = ?,
                last_sign_in_at = ?
         WHERE id = ?",
        identity.sub,
        identity.email,
        name,
        identity.picture,
        hd,
        now,
        id
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The user with this normalized email, if any.
#[expect(dead_code, reason = "the email sign-in verify step is the caller")]
pub(crate) async fn find_by_email(
    conn: &mut SqliteConnection,
    email: &str,
) -> sqlx::Result<Option<UserId>> {
    sqlx::query_scalar!(r#"SELECT id AS "id: UserId" FROM users WHERE email = ?"#, email)
        .fetch_optional(conn)
        .await
}

/// Creates a user who has only an email: the name is the address and there is
/// no Google account or `hd`.
#[expect(dead_code, reason = "the email sign-in verify step is the caller")]
pub(crate) async fn create_for_email(
    conn: &mut SqliteConnection,
    email: &str,
    now: UnixMillis,
) -> sqlx::Result<UserId> {
    let id = UserId::new();
    sqlx::query!(
        "INSERT INTO users (id, google_sub, email, name, picture_url, hd, created_at, last_sign_in_at)
         VALUES (?, NULL, ?, ?, NULL, NULL, ?, ?)",
        id,
        email,
        email,
        now,
        now
    )
    .execute(conn)
    .await?;
    Ok(id)
}

/// Records a sign-in that changes nothing else about the user.
#[expect(dead_code, reason = "the email sign-in verify step is the caller")]
pub(crate) async fn touch_sign_in(
    conn: &mut SqliteConnection,
    id: UserId,
    now: UnixMillis,
) -> sqlx::Result<()> {
    sqlx::query!("UPDATE users SET last_sign_in_at = ? WHERE id = ?", now, id)
        .execute(conn)
        .await?;
    Ok(())
}
