//! What the platform holds for email sign-in.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context as _;

use super::policies::Policies;
use crate::config::{Config, MailTransport};
use crate::mail::{Mailer, build_mailer};

/// Email sign-in as the routes use it: who may sign up, how long a key lives
/// and where the mail goes.
#[derive(Debug)]
pub(crate) struct EmailAuth {
    pub(crate) policies: Policies,
    pub(crate) ttl: Duration,
    /// `public_url` without a trailing slash, the start of the emailed link.
    pub(crate) link_base: String,
    pub(crate) mailer: Arc<dyn Mailer>,
    #[cfg(feature = "test-hooks")]
    pub(crate) mailbox: Option<crate::mail::TestMailbox>,
}

impl EmailAuth {
    /// Builds email sign-in from `auth.email`. `None` when it is not
    /// configured.
    ///
    /// # Errors
    ///
    /// When a policy glob or the mailer settings are invalid, or the SMTP URL
    /// names a user and the password variable is not set.
    pub(crate) fn build(config: &Config) -> anyhow::Result<Option<Self>> {
        let (Some(email), Some(public_url)) = (&config.auth.email, &config.public_url) else {
            return Ok(None);
        };
        let policies = Policies::from_config(&email.policies).context("auth.email.policies")?;
        let ttl = Duration::from_mins(u64::from(email.key_ttl_minutes));
        let link_base = public_url.as_str().trim_end_matches('/').to_owned();
        #[cfg(feature = "test-hooks")]
        let mut mailbox = None;
        let mailer: Arc<dyn Mailer> = match &email.transport {
            MailTransport::Smtp(smtp) => {
                let password = if smtp.url.username().is_empty() {
                    None
                } else {
                    Some(std::env::var(&smtp.password_env).with_context(|| {
                        format!(
                            "auth.email needs the SMTP password in the environment variable {}",
                            smtp.password_env
                        )
                    })?)
                };
                build_mailer(email, password).context("building the auth.email mailer")?
            }
            #[cfg(feature = "test-hooks")]
            MailTransport::TestSink {} => {
                let sink = crate::mail::TestMailbox::default();
                mailbox = Some(sink.clone());
                Arc::new(sink)
            }
        };
        Ok(Some(Self {
            policies,
            ttl,
            link_base,
            mailer,
            #[cfg(feature = "test-hooks")]
            mailbox,
        }))
    }

    /// The link a mail carries for `token`.
    pub(crate) fn link(&self, token: &str) -> String {
        format!("{}/sign-in/email?token={token}", self.link_base)
    }
}
