//! Sign-in mail. Core sends auth mail only; a general mailing feature is a
//! module's job. [`SmtpMailer`] sends over SMTP, and a `test-hooks` build can
//! keep mail in a [`TestMailbox`] instead.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context as _;
use async_trait::async_trait;
use lettre::message::Mailbox;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport as _, Message, Tokio1Executor};
use serde::Serialize;
use url::Url;

use crate::config::{EmailConfig, MailTransport, SmtpConfig};

/// How long one SMTP exchange may take.
const SMTP_TIMEOUT: Duration = Duration::from_secs(10);

/// One plain-text sign-in mail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuthMail {
    /// The recipient address.
    pub to: String,
    /// The subject line.
    pub subject: String,
    /// The plain-text body.
    pub text: String,
}

/// Sends sign-in mail.
#[async_trait]
pub trait Mailer: fmt::Debug + Send + Sync + 'static {
    /// Sends `mail`.
    ///
    /// # Errors
    ///
    /// When the recipient is not an address, or the server refuses the mail
    /// or does not answer in time.
    async fn send(&self, mail: AuthMail) -> anyhow::Result<()>;
}

/// Sends mail over SMTP with rustls.
#[derive(Debug, Clone)]
pub struct SmtpMailer {
    from: Mailbox,
    transport: AsyncSmtpTransport<Tokio1Executor>,
}

impl SmtpMailer {
    /// A mailer for `smtp`. `password` is the value of `smtp.password_env`,
    /// read by the caller. It is needed when the URL names a user and
    /// ignored when it does not. Opens no connection.
    ///
    /// # Errors
    ///
    /// When `from` or the URL does not parse, or the URL names a user and
    /// `password` is `None`.
    pub fn new(from: &str, smtp: &SmtpConfig, password: Option<String>) -> anyhow::Result<Self> {
        let from: Mailbox = from.parse().with_context(|| format!("parsing mail from {from:?}"))?;
        let mut builder = AsyncSmtpTransport::<Tokio1Executor>::from_url(smtp.url.as_str())
            .with_context(|| format!("parsing the SMTP url {}", redact(&smtp.url)))?
            .timeout(Some(SMTP_TIMEOUT));
        if !smtp.url.username().is_empty() {
            let password = password.with_context(|| {
                format!("the SMTP password variable ${} is not set", smtp.password_env)
            })?;
            builder = builder
                .credentials(Credentials::new(percent_decode(smtp.url.username()), password));
        }
        Ok(Self { from, transport: builder.build() })
    }

    fn message(&self, mail: &AuthMail) -> anyhow::Result<Message> {
        let to: Mailbox =
            mail.to.parse().with_context(|| format!("parsing recipient {:?}", mail.to))?;
        Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(&mail.subject)
            .body(mail.text.clone())
            .context("building the message")
    }
}

#[async_trait]
impl Mailer for SmtpMailer {
    async fn send(&self, mail: AuthMail) -> anyhow::Result<()> {
        let message = self.message(&mail)?;
        self.transport.send(message).await.context("sending over SMTP")?;
        Ok(())
    }
}

/// The mailer for `email.transport`. `password` is the value of the SMTP
/// password variable, which the caller reads.
///
/// # Errors
///
/// When the SMTP settings do not build a mailer, or the transport is the test
/// sink, which the platform builds itself so it can share the mailbox with
/// the `/__test/mail` route.
pub fn build_mailer(
    email: &EmailConfig,
    password: Option<String>,
) -> anyhow::Result<Arc<dyn Mailer>> {
    match &email.transport {
        MailTransport::Smtp(smtp) => Ok(Arc::new(SmtpMailer::new(&email.from, smtp, password)?)),
        #[cfg(feature = "test-hooks")]
        MailTransport::TestSink {} => {
            anyhow::bail!("the test_sink transport needs the platform's TestMailbox")
        }
    }
}

/// The user name part of the URL is percent-encoded; `@` in it must be `%40`.
fn percent_decode(text: &str) -> String {
    url::form_urlencoded::parse(format!("u={text}").as_bytes())
        .next()
        .map_or_else(|| text.to_owned(), |(_, v)| v.into_owned())
}

fn redact(url: &Url) -> String {
    let mut url = url.clone();
    // Ignored on purpose: these fail only for URLs that can't carry a password.
    let _ignored = url.set_password(None);
    url.to_string()
}

#[cfg(feature = "test-hooks")]
pub use self::test_mailbox::TestMailbox;

#[cfg(feature = "test-hooks")]
mod test_mailbox {
    use std::collections::{HashMap, VecDeque};
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

    use async_trait::async_trait;
    use axum::Router;
    use axum::extract::{Path, State};
    use axum::http::{Method, StatusCode};
    use axum::response::{IntoResponse as _, Response};
    use axum::routing::any;

    use super::{AuthMail, Mailer};

    /// Mails kept per address; the oldest drop first.
    const MAX_MAILS: usize = 20;

    type Boxes = Arc<Mutex<HashMap<String, VecDeque<AuthMail>>>>;

    /// A [`Mailer`] that keeps mail in memory, for tests. Clones share one
    /// store. [`TestMailbox::router`] serves it at `/__test/mail/{address}`:
    /// GET lists the mail as `{"mails": [...]}` and DELETE clears it.
    #[derive(Debug, Clone, Default)]
    pub struct TestMailbox {
        boxes: Boxes,
    }

    fn lock(boxes: &Boxes) -> MutexGuard<'_, HashMap<String, VecDeque<AuthMail>>> {
        boxes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    impl TestMailbox {
        /// The mail kept for `to`, oldest first. The address is matched
        /// without regard to case.
        #[must_use]
        pub fn mails(&self, to: &str) -> Vec<AuthMail> {
            lock(&self.boxes)
                .get(&to.to_lowercase())
                .map_or_else(Vec::new, |queue| queue.iter().cloned().collect())
        }

        fn clear(&self, to: &str) {
            lock(&self.boxes).remove(&to.to_lowercase());
        }

        /// Routes for `/__test/mail/{address}`.
        pub fn router(&self) -> Router {
            Router::new().route("/__test/mail/{address}", any(handle)).with_state(self.clone())
        }
    }

    #[async_trait]
    impl Mailer for TestMailbox {
        async fn send(&self, mail: AuthMail) -> anyhow::Result<()> {
            let mut all = lock(&self.boxes);
            let queue = all.entry(mail.to.to_lowercase()).or_default();
            if queue.len() >= MAX_MAILS {
                queue.pop_front();
            }
            queue.push_back(mail);
            drop(all);
            Ok(())
        }
    }

    async fn handle(
        State(mailbox): State<TestMailbox>,
        Path(address): Path<String>,
        method: Method,
    ) -> Response {
        match method {
            Method::GET => {
                axum::Json(serde_json::json!({ "mails": mailbox.mails(&address) })).into_response()
            }
            Method::DELETE => {
                mailbox.clear(&address);
                StatusCode::NO_CONTENT.into_response()
            }
            _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
        }
    }

    #[cfg(test)]
    mod tests {
        use axum_test::TestServer;
        use serde_json::{Value, json};

        use super::*;

        fn mail(to: &str, text: &str) -> AuthMail {
            AuthMail { to: to.to_owned(), subject: "Sign in".to_owned(), text: text.to_owned() }
        }

        #[tokio::test]
        async fn keeps_mail_per_lowercased_address() {
            let mailbox = TestMailbox::default();
            let shared = mailbox.clone();
            shared.send(mail("Ada@Example.com", "one")).await.unwrap();
            mailbox.send(mail("bob@example.com", "other")).await.unwrap();
            assert_eq!(mailbox.mails("ada@example.com"), [mail("Ada@Example.com", "one")]);
            assert_eq!(mailbox.mails("ADA@example.com").len(), 1, "lookup ignores case");
            assert!(mailbox.mails("nobody@example.com").is_empty(), "unknown address");
        }

        #[tokio::test]
        async fn keeps_the_newest_twenty() {
            let mailbox = TestMailbox::default();
            for n in 0..=MAX_MAILS {
                mailbox.send(mail("a@example.com", &n.to_string())).await.unwrap();
            }
            let kept = mailbox.mails("a@example.com");
            assert_eq!(kept.len(), MAX_MAILS, "bounded");
            assert_eq!(kept.first().map(|m| m.text.as_str()), Some("1"), "oldest dropped");
        }

        #[tokio::test]
        async fn the_router_lists_and_clears() {
            let mailbox = TestMailbox::default();
            let server = TestServer::new(mailbox.router());
            mailbox.send(mail("a@example.com", "hello")).await.unwrap();
            let seen: Value = server.get("/__test/mail/A@example.com").await.json();
            assert_eq!(
                seen,
                json!({"mails": [{"to": "a@example.com", "subject": "Sign in", "text": "hello"}]})
            );
            server.delete("/__test/mail/a@example.com").await.assert_status(StatusCode::NO_CONTENT);
            let after: Value = server.get("/__test/mail/a@example.com").await.json();
            assert_eq!(after, json!({"mails": []}), "cleared");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn smtp(url: &str) -> SmtpConfig {
        SmtpConfig { url: Url::parse(url).unwrap(), password_env: "SMTP_PASSWORD".to_owned() }
    }

    fn mailer() -> SmtpMailer {
        SmtpMailer::new("bizkit <noreply@example.com>", &smtp("smtp://localhost:1025"), None)
            .unwrap()
    }

    #[test]
    fn user_names_are_percent_decoded() {
        assert_eq!(percent_decode("signin%40example.com"), "signin@example.com", "at sign");
        assert_eq!(percent_decode("plain"), "plain", "no escapes");
        assert_eq!(percent_decode("a+b"), "a b", "form decoding turns + into a space");
    }

    #[test]
    fn urls_are_redacted_in_errors() {
        let url = Url::parse("smtps://user:secret@mail.example.com:465").unwrap();
        assert!(!redact(&url).contains("secret"), "password removed: {}", redact(&url));
    }

    #[test]
    fn a_named_user_needs_the_password() {
        let config = smtp("smtps://signin%40example.com@mail.example.com:465");
        let err = SmtpMailer::new("a@example.com", &config, None).unwrap_err();
        assert!(format!("{err:#}").contains("$SMTP_PASSWORD"), "{err:#}");
        assert!(SmtpMailer::new("a@example.com", &config, Some("pw".to_owned())).is_ok(), "set");
    }

    #[test]
    fn a_relay_without_a_user_needs_no_password() {
        assert!(SmtpMailer::new("a@example.com", &smtp("smtp://localhost:25"), None).is_ok());
    }

    #[test]
    fn a_bad_sender_is_refused() {
        assert!(SmtpMailer::new("nope", &smtp("smtp://localhost:25"), None).is_err(), "from");
    }

    #[test]
    fn the_message_has_sender_recipient_subject_and_body() {
        let mail = AuthMail {
            to: "ada@example.com".to_owned(),
            subject: "Sign in".to_owned(),
            text: "Your code is ABCD1234".to_owned(),
        };
        let text = String::from_utf8(mailer().message(&mail).unwrap().formatted()).unwrap();
        assert!(text.contains("From: bizkit <noreply@example.com>"), "{text}");
        assert!(text.contains("To: ada@example.com"), "{text}");
        assert!(text.contains("Subject: Sign in"), "{text}");
        assert!(text.contains("Your code is ABCD1234"), "{text}");
    }

    #[tokio::test]
    async fn a_bad_recipient_fails_before_any_connection() {
        let mail = AuthMail {
            to: "not an address".to_owned(),
            subject: String::new(),
            text: String::new(),
        };
        let err = mailer().send(mail).await.unwrap_err();
        assert!(format!("{err:#}").contains("parsing recipient"), "{err:#}");
    }

    #[test]
    fn build_mailer_makes_an_smtp_mailer() {
        let email = EmailConfig {
            from: "a@example.com".to_owned(),
            transport: MailTransport::Smtp(smtp("smtp://localhost:25")),
            key_ttl_minutes: 15,
            policies: Vec::new(),
        };
        assert!(build_mailer(&email, None).is_ok(), "smtp");
    }
}
