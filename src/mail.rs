//! Mail over SMTP, which Laravel for Rust has no transport for.
//!
//! No queue worker runs and mail goes out inside the request, so the transport checks and maps the email
//! at once, then delivers it in the background, which a deploy waits for. A slow or failing mail server then neither holds the
//! request nor shows in its answer, which keeps the password reset form from telling which addresses have
//! an account. A failed delivery is reported and not retried.

use std::time::Duration;

use laravel::Error;
use laravel::config::Section;
use laravel::mail::{Address, Email, SentMessage, Transport};
use laravel::task;
use lettre::message::{Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

/// How long to wait for the mail server to connect, and then to answer each step of a send.
const TIMEOUT: Duration = Duration::from_secs(10);

/// The SMTP account, read from `MAIL_HOST`, `MAIL_PORT`, `MAIL_USERNAME` and `MAIL_PASSWORD`.
/// The application starts without them. Only a send by the `smtp` mailer needs them.
#[derive(Clone, Debug, Section)]
pub struct Smtp {
    #[env("MAIL_HOST")]
    pub host: Option<String>,
    #[env("MAIL_PORT", default = 465)]
    pub port: u16,
    #[env("MAIL_USERNAME")]
    pub username: Option<String>,
    #[env("MAIL_PASSWORD")]
    pub password: Option<Secret>,
}

/// A password that no `Debug` output, error or log shows.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(***)")
    }
}

impl std::str::FromStr for Secret {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self(value.to_owned()))
    }
}

#[derive(Debug, thiserror::Error)]
enum SmtpError {
    #[error("{0} isn't set, so the smtp mailer can't send")]
    Missing(&'static str),
    #[error("the smtp mailer can't send {0}")]
    Unsupported(&'static str),
    #[error("the smtp mailer can't map the email: {0}")]
    Invalid(String),
}

impl Smtp {
    /// Connects with implicit TLS, which checks the server's certificate.
    fn client(&self) -> laravel::Result<AsyncSmtpTransport<Tokio1Executor>> {
        let host = self.host.as_deref().ok_or(SmtpError::Missing("MAIL_HOST"))?;
        let username = self.username.as_deref().ok_or(SmtpError::Missing("MAIL_USERNAME"))?;
        let password = self.password.as_ref().ok_or(SmtpError::Missing("MAIL_PASSWORD"))?;

        Ok(AsyncSmtpTransport::<Tokio1Executor>::relay(host)
            .map_err(|error| Error::msg(format!("the smtp mailer can't use MAIL_HOST: {error}")))?
            .port(self.port)
            .credentials(Credentials::new(username.to_owned(), password.expose().to_owned()))
            .timeout(Some(TIMEOUT))
            .build())
    }
}

pub struct SmtpTransport {
    pub smtp: Smtp,
}

impl Transport for SmtpTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let message = message(email)?;
        let client = self.smtp.client()?;
        let id = email.id().to_owned();

        task::background(async move {
            tokio::time::timeout(TIMEOUT, client.send(message))
                .await
                .map_err(|_| Error::msg("the smtp mailer's delivery timed out"))?
                .map_err(|error| Error::msg(format!("the smtp mailer couldn't deliver an email: {error}")))?;

            Ok(())
        })?;

        Ok(SentMessage::new(id))
    }
}

/// Maps an email onto the message that goes over SMTP. An email that carries what SMTP can't send here, such
/// as an attachment, is an error: nothing is dropped.
pub fn message(email: &Email) -> laravel::Result<Message> {
    if !email.attachments().is_empty() {
        return Err(SmtpError::Unsupported("an attachment or an inline image").into());
    }
    if !email.headers().is_empty() {
        return Err(SmtpError::Unsupported("a custom header").into());
    }
    if !email.tags().is_empty() {
        return Err(SmtpError::Unsupported("a tag").into());
    }

    let domain = email
        .from()
        .email()
        .rsplit_once('@')
        .map_or("localhost", |(_, domain)| domain);
    let mut builder = Message::builder()
        .message_id(Some(format!("<{}@{domain}>", email.id())))
        .from(mailbox(email.from())?)
        .subject(email.subject());
    for address in email.to() {
        builder = builder.to(mailbox(address)?);
    }
    for address in email.cc() {
        builder = builder.cc(mailbox(address)?);
    }
    for address in email.bcc() {
        builder = builder.bcc(mailbox(address)?);
    }
    for address in email.reply_to() {
        builder = builder.reply_to(mailbox(address)?);
    }

    let message = match (email.text(), email.html()) {
        (Some(text), Some(html)) => {
            builder.multipart(MultiPart::alternative_plain_html(text.to_owned(), html.to_owned()))
        }
        (None, Some(html)) => builder.singlepart(SinglePart::html(html.to_owned())),
        (Some(text), None) => builder.singlepart(SinglePart::plain(text.to_owned())),
        (None, None) => return Err(SmtpError::Invalid("it has no body".into()).into()),
    };
    message.map_err(|error| SmtpError::Invalid(error.to_string()).into())
}

fn mailbox(address: &Address) -> laravel::Result<Mailbox> {
    let email = address
        .email()
        .parse()
        .map_err(|error: lettre::address::AddressError| SmtpError::Invalid(error.to_string()))?;

    Ok(Mailbox::new(address.name().map(str::to_owned), email))
}
