//! Members and the rule that a workspace always has an admin.

use serde::Serialize;
use utoipa::ToSchema;

use crate::ids::UserId;
use crate::ops::Role;
use crate::time::UnixMillis;

/// A member of a workspace.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct Member {
    /// The user.
    pub user_id: UserId,
    /// Their email address.
    pub email: String,
    /// Their display name.
    pub name: String,
    /// Their profile picture, if they have one.
    pub picture_url: Option<String>,
    /// Their role in this workspace.
    pub role: Role,
    /// When they joined.
    pub joined_at: UnixMillis,
}

/// True when a change would leave the workspace without an admin: the member
/// is an admin now, is the only one, and ends up as a member or gone.
/// `next` is the role after the change, `None` for a removal.
pub(super) fn leaves_no_admin(admins: i64, current: Role, next: Option<Role>) -> bool {
    current == Role::Admin && next != Some(Role::Admin) && admins <= 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_admin_stays() {
        assert!(leaves_no_admin(1, Role::Admin, None), "remove the only admin");
        assert!(leaves_no_admin(1, Role::Admin, Some(Role::Member)), "demote the only admin");
        assert!(!leaves_no_admin(2, Role::Admin, None), "another admin remains");
        assert!(!leaves_no_admin(1, Role::Admin, Some(Role::Admin)), "no change");
        assert!(!leaves_no_admin(1, Role::Member, None), "a member can go");
    }
}
