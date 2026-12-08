//! Who Google says the visitor is, and whether this instance admits them.

/// Why a sign-in ends at the sign-in page instead of a session. Each variant
/// has the code that `/sign-in?error=<code>` carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInFailure {
    /// The account is not one this instance admits: its `hd` claim is
    /// missing or not allowed, or its email is not verified.
    NotAllowed,
    /// The sign-in attempt is unknown, expired or already used.
    Expired,
    /// The provider or the token exchange failed.
    Failed,
    /// Google sign-in is not configured.
    Unavailable,
}

impl SignInFailure {
    /// The `error` query value on the sign-in page.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::NotAllowed => "not_allowed",
            Self::Expired => "expired",
            Self::Failed => "failed",
            Self::Unavailable => "unavailable",
        }
    }
}

/// The claims of a verified ID token that sign-in uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// The stable Google account ID (`sub`).
    pub sub: String,
    /// The email address.
    pub email: String,
    /// Whether Google verified the email address.
    pub email_verified: bool,
    /// The display name, if any.
    pub name: Option<String>,
    /// The profile picture URL, if any.
    pub picture: Option<String>,
    /// The Google Workspace domain the account belongs to. Consumer accounts
    /// such as `gmail.com` have none.
    pub hd: Option<String>,
}

impl Identity {
    /// Admits the account when Google verified its email and its `hd` claim
    /// is one of `allowed_domains`. The comparison ignores case, and
    /// `allowed_domains` holds lowercase names.
    ///
    /// The email's own domain is not enough: only `hd` proves the account
    /// belongs to the workspace, because anyone can register a Google
    /// account with an outside address that has the same domain.
    ///
    /// # Errors
    ///
    /// [`SignInFailure::NotAllowed`].
    pub fn admit(&self, allowed_domains: &[String]) -> Result<(), SignInFailure> {
        let hd = self.hd.as_deref().map(str::to_lowercase);
        let in_domain = hd.is_some_and(|hd| allowed_domains.contains(&hd));
        if self.email_verified && !self.email.is_empty() && in_domain {
            Ok(())
        } else {
            Err(SignInFailure::NotAllowed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(email: &str, hd: Option<&str>, verified: bool) -> Identity {
        Identity {
            sub: "1".to_owned(),
            email: email.to_owned(),
            email_verified: verified,
            name: None,
            picture: None,
            hd: hd.map(ToOwned::to_owned),
        }
    }

    fn allowed() -> Vec<String> {
        vec!["example.com".to_owned()]
    }

    #[test]
    fn an_allowed_hd_with_a_verified_email_is_admitted() {
        assert_eq!(identity("a@example.com", Some("example.com"), true).admit(&allowed()), Ok(()));
        assert_eq!(
            identity("a@example.com", Some("Example.COM"), true).admit(&allowed()),
            Ok(()),
            "hd is compared without case"
        );
    }

    #[test]
    fn every_other_account_is_refused() {
        let refused = Err(SignInFailure::NotAllowed);
        assert_eq!(identity("a@gmail.com", None, true).admit(&allowed()), refused, "no hd");
        assert_eq!(
            identity("a@example.com", None, true).admit(&allowed()),
            refused,
            "an allowed email domain without hd"
        );
        assert_eq!(
            identity("a@other.test", Some("other.test"), true).admit(&allowed()),
            refused,
            "another domain"
        );
        assert_eq!(
            identity("a@example.com", Some("example.com"), false).admit(&allowed()),
            refused,
            "unverified email"
        );
        assert_eq!(identity("a@example.com", Some("example.com"), true).admit(&[]), refused);
    }

    #[test]
    fn codes_match_the_sign_in_page() {
        assert_eq!(SignInFailure::NotAllowed.code(), "not_allowed", "not_allowed");
        assert_eq!(SignInFailure::Expired.code(), "expired", "expired");
        assert_eq!(SignInFailure::Failed.code(), "failed", "failed");
        assert_eq!(SignInFailure::Unavailable.code(), "unavailable", "unavailable");
    }
}
