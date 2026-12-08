//! Who may call an operation: access rules, levels, roles and principals.

use std::fmt;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::ids::{SessionId, TokenId, UserId, WorkspaceId};

/// How much an operation needs. `Admin` implies `Write`, which implies `Read`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Look, don't touch.
    Read,
    /// Create and change.
    Write,
    /// Manage the workspace itself: members, tokens, settings.
    Admin,
}

impl Level {
    /// The level as it appears in docs and logs.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Admin => "admin",
        }
    }
}

/// Who may call an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Anyone, signed in or not.
    Public,
    /// Any signed-in user, outside any workspace. Tokens can't call these.
    User,
    /// Callers with this level in the `{workspace_id}` the path names.
    Workspace(Level),
    /// Callers with this level in the `{workspace_id}` the path names, for a
    /// `{project_id}` that belongs to it.
    Project(Level),
}

impl Access {
    /// The level a workspace or project operation needs.
    #[must_use]
    pub const fn level(self) -> Option<Level> {
        match self {
            Self::Workspace(level) | Self::Project(level) => Some(level),
            Self::Public | Self::User => None,
        }
    }
}

impl fmt::Display for Access {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Public => f.write_str("public"),
            Self::User => f.write_str("user"),
            Self::Workspace(level) => write!(f, "workspace:{}", level.as_str()),
            Self::Project(level) => write!(f, "project:{}", level.as_str()),
        }
    }
}

/// A member's role in a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Every level.
    Admin,
    /// Read and write.
    Member,
}

impl Role {
    /// True when the role allows `level`.
    #[must_use]
    pub fn grants(self, level: Level) -> bool {
        match self {
            Self::Admin => true,
            Self::Member => level <= Level::Write,
        }
    }

    /// The role as stored in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Member => "member",
        }
    }

    /// Parses the stored form.
    ///
    /// # Errors
    ///
    /// When `text` isn't `admin` or `member`.
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        match text {
            "admin" => Ok(Self::Admin),
            "member" => Ok(Self::Member),
            other => anyhow::bail!("unknown role {other:?}"),
        }
    }
}

/// What an API token may do. It never reaches `Admin`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum TokenLevel {
    /// Read only.
    Read,
    /// Read and write.
    Write,
}

impl TokenLevel {
    /// True when the token level allows `level`.
    #[must_use]
    pub fn grants(self, level: Level) -> bool {
        match self {
            Self::Read => level == Level::Read,
            Self::Write => level <= Level::Write,
        }
    }

    /// The level as stored in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }

    /// Parses the stored form.
    ///
    /// # Errors
    ///
    /// When `text` isn't `read` or `write`.
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        match text {
            "read" => Ok(Self::Read),
            "write" => Ok(Self::Write),
            other => anyhow::bail!("unknown token level {other:?}"),
        }
    }
}

/// The authenticated caller. A later auth middleware inserts it as a request
/// extension; without one the caller is anonymous.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Principal {
    /// A signed-in user, through a session.
    User(UserPrincipal),
    /// An API token, bound to one workspace.
    Token(TokenPrincipal),
}

impl Principal {
    /// A stable key for per-caller state such as cursors: `user:<id>` or `token:<id>`.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::User(user) => format!("user:{}", user.user_id),
            Self::Token(token) => format!("token:{}", token.token_id),
        }
    }
}

/// A signed-in user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserPrincipal {
    /// The user.
    pub user_id: UserId,
    /// Their normalized email.
    pub email: String,
    /// The session the request signed in with.
    pub session_id: SessionId,
}

/// An API token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenPrincipal {
    /// The token.
    pub token_id: TokenId,
    /// The one workspace the token works in.
    pub workspace_id: WorkspaceId,
    /// What the token may do there.
    pub level: TokenLevel,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_grant_levels() {
        assert!(Role::Member.grants(Level::Write), "member writes");
        assert!(!Role::Member.grants(Level::Admin), "member isn't admin");
        assert!(Role::Admin.grants(Level::Admin), "admin is admin");
    }

    #[test]
    fn tokens_never_reach_admin() {
        assert!(TokenLevel::Read.grants(Level::Read), "read reads");
        assert!(!TokenLevel::Read.grants(Level::Write), "read can't write");
        assert!(TokenLevel::Write.grants(Level::Read), "write reads");
        assert!(TokenLevel::Write.grants(Level::Write), "write writes");
        assert!(!TokenLevel::Write.grants(Level::Admin), "write isn't admin");
    }

    #[test]
    fn stored_forms_round_trip() {
        for role in [Role::Admin, Role::Member] {
            assert_eq!(Role::parse(role.as_str()).unwrap(), role, "role");
        }
        for level in [TokenLevel::Read, TokenLevel::Write] {
            assert_eq!(TokenLevel::parse(level.as_str()).unwrap(), level, "token level");
        }
        assert!(Role::parse("owner").is_err(), "unknown role");
        assert!(TokenLevel::parse("admin").is_err(), "a token can't be admin");
    }

    #[test]
    fn principal_keys_name_the_kind() {
        let user = Principal::User(UserPrincipal {
            user_id: UserId::new(),
            email: "a@b.c".into(),
            session_id: SessionId::new(),
        });
        let token = Principal::Token(TokenPrincipal {
            token_id: TokenId::new(),
            workspace_id: WorkspaceId::new(),
            level: TokenLevel::Read,
        });
        assert!(user.key().starts_with("user:"), "user key");
        assert!(token.key().starts_with("token:"), "token key");
    }

    #[test]
    fn access_displays_for_docs() {
        assert_eq!(Access::Project(Level::Write).to_string(), "project:write", "project");
        assert_eq!(Access::Workspace(Level::Admin).to_string(), "workspace:admin", "workspace");
        assert_eq!(Access::Public.level(), None, "public has no level");
    }
}
