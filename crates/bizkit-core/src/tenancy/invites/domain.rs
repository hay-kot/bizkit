//! What an invite is and when it works.

use std::time::Duration;

use serde::Serialize;
use utoipa::ToSchema;

use crate::auth::{hash_secret, random_secret};
use crate::ids::{InviteId, UserId};
use crate::ops::Role;
use crate::time::UnixMillis;

/// How long a new invite works.
pub(super) const LIFETIME: Duration = Duration::from_hours(7 * 24);

/// The most uses one invite may allow.
pub(super) const MAX_USES: i64 = 50;

/// An invite token and the hash the database keeps.
#[derive(Debug)]
pub(crate) struct NewToken {
    pub(crate) secret: String,
    pub(crate) hash: String,
}

/// A fresh token: 32 random bytes in base64url. Only the SHA-256 is stored.
pub(crate) fn new_token() -> NewToken {
    let secret = random_secret();
    let hash = hash_secret(&secret);
    NewToken { secret, hash }
}

/// Where an invite stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum InviteStatus {
    /// It can be accepted.
    Active,
    /// An admin revoked it.
    Revoked,
    /// It passed its expiry.
    Expired,
    /// Every use is taken.
    UsedUp,
}

/// An invite, without its token.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct Invite {
    /// The invite.
    pub id: InviteId,
    /// The role the invited user gets.
    pub role: Role,
    /// The admin who made it.
    pub created_by: UserId,
    /// When it was made.
    pub created_at: UnixMillis,
    /// When it stops working.
    pub expires_at: UnixMillis,
    /// How many people may use it.
    pub max_uses: i64,
    /// How many have.
    pub uses: i64,
    /// When an admin revoked it, if one did.
    pub revoked_at: Option<UnixMillis>,
    /// Derived from the fields above and the time of the request.
    pub status: InviteStatus,
}

/// The status of an invite at `now`. A revoked invite is `Revoked` even when
/// it also expired.
pub(super) fn status(
    revoked_at: Option<UnixMillis>,
    expires_at: UnixMillis,
    max_uses: i64,
    uses: i64,
    now: UnixMillis,
) -> InviteStatus {
    if revoked_at.is_some() {
        InviteStatus::Revoked
    } else if expires_at <= now {
        InviteStatus::Expired
    } else if uses >= max_uses {
        InviteStatus::UsedUp
    } else {
        InviteStatus::Active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_follows_revoked_expiry_and_uses() {
        let now = UnixMillis(1_000);
        let live = UnixMillis(2_000);
        assert_eq!(status(None, live, 2, 1, now), InviteStatus::Active);
        assert_eq!(status(None, live, 1, 1, now), InviteStatus::UsedUp);
        assert_eq!(status(None, UnixMillis(1_000), 2, 0, now), InviteStatus::Expired);
        assert_eq!(status(Some(now), UnixMillis(10), 1, 1, now), InviteStatus::Revoked);
    }

    #[test]
    fn tokens_are_random_and_hashed() {
        let a = new_token();
        let b = new_token();
        assert_ne!(a.secret, b.secret);
        assert_eq!(a.secret.len(), 43, "32 bytes in base64url");
        assert_eq!(a.hash, hash_secret(&a.secret));
        assert_ne!(a.hash, a.secret);
    }
}
