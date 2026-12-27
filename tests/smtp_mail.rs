//! The SMTP transport, without the network: a local listener that never answers stands in for a mail server.

use std::net::TcpListener;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use app::mail::{Smtp, message};
use app::models::User;
use laravel::auth::ResetPasswordEmail;
use laravel::mail::{self, Attachment, Mailable, Message};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

const PASSWORD: &str = "hunter2-secret";

fn smtp_app(variables: &[(&str, &str)]) -> Application {
    let mut app = app::testing::configure().with_env("MAIL_MAILER", "smtp");
    for (name, value) in variables {
        app = app.with_env(*name, *value);
    }
    app.create()
}

fn app_without_smtp_variables() -> Application {
    smtp_app(&[])
}

fn app_with_a_host() -> Application {
    smtp_app(&[("MAIL_HOST", "smtp.example.com")])
}

fn app_with_a_host_and_a_username() -> Application {
    smtp_app(&[("MAIL_HOST", "smtp.example.com"), ("MAIL_USERNAME", "sender")])
}

/// Accepts connections in the operating system's queue and never speaks, as a mail server that hangs.
fn silent_port() -> u16 {
    static SERVER: OnceLock<TcpListener> = OnceLock::new();
    SERVER
        .get_or_init(|| TcpListener::bind("127.0.0.1:0").expect("a free local port"))
        .local_addr()
        .expect("the port")
        .port()
}

fn app_with_a_server_that_hangs() -> Application {
    let port = silent_port().to_string();
    smtp_app(&[
        ("MAIL_HOST", "127.0.0.1"),
        ("MAIL_PORT", &port),
        ("MAIL_USERNAME", "sender"),
        ("MAIL_PASSWORD", PASSWORD),
    ])
}

fn rendered(message: Message) -> laravel::mail::Email {
    mail::render(message).expect("a renderable message")
}

fn formatted(email: &laravel::mail::Email) -> String {
    String::from_utf8(message(email).expect("a mappable email").formatted()).expect("text")
}

#[laravel::test]
async fn the_message_carries_every_address_the_subject_and_both_bodies(_app: Application) {
    let email = rendered(
        Message::new()
            .from(("sender@example.com", "Ashween Travel"))
            .to("ada@example.com")
            .cc("grace@example.com")
            .bcc("hidden@example.com")
            .reply_to("help@example.com")
            .subject("Your link")
            .html("<p>Open the <b>link</b></p>")
            .text("Open the link"),
    );

    let mapped = message(&email).expect("a mappable email");
    let recipients: Vec<String> = mapped.envelope().to().iter().map(ToString::to_string).collect();
    assert_eq!(
        recipients,
        ["ada@example.com", "grace@example.com", "hidden@example.com"]
    );
    assert_eq!(
        mapped.envelope().from().map(ToString::to_string).as_deref(),
        Some("sender@example.com")
    );

    let text = formatted(&email);
    assert!(text.contains("Ashween Travel"), "{text}");
    assert!(text.contains("To: ada@example.com"), "{text}");
    assert!(text.contains("Cc: grace@example.com"), "{text}");
    assert!(text.contains("Reply-To: help@example.com"), "{text}");
    assert!(text.contains("Subject: Your link"), "{text}");
    assert!(text.contains("multipart/alternative"), "{text}");
    assert!(text.contains("<p>Open the <b>link</b></p>"), "{text}");
    assert!(text.contains("Open the link"), "{text}");
    assert!(
        !text.contains("hidden@example.com"),
        "a blind copy shows in the headers: {text}"
    );
}

#[laravel::test]
async fn a_message_with_one_body_keeps_it_as_it_is(_app: Application) {
    let html_only = formatted(&rendered(
        Message::new().to("ada@example.com").subject("Hi").html("<p>Hi</p>"),
    ));
    assert!(
        html_only.contains("text/html") && !html_only.contains("text/plain"),
        "{html_only}"
    );

    let text_only = formatted(&rendered(Message::new().to("ada@example.com").subject("Hi").text("Hi")));
    assert!(
        text_only.contains("text/plain") && !text_only.contains("text/html"),
        "{text_only}"
    );
}

#[laravel::test]
async fn what_the_transport_cannot_send_is_an_error_not_a_dropped_part(_app: Application) {
    let attached = rendered(
        Message::new()
            .to("ada@example.com")
            .subject("Invoice")
            .text("See attached")
            .attach(Attachment::from_bytes("pdf", "invoice.pdf")),
    );
    let error = message(&attached)
        .expect_err("an attachment can't be dropped")
        .to_string();
    assert!(error.contains("attachment"), "{error}");

    let headed = rendered(
        Message::new()
            .to("ada@example.com")
            .subject("News")
            .text("News")
            .header("List-Unsubscribe", "<mailto:stop@example.com>"),
    );
    let error = message(&headed).expect_err("a header can't be dropped").to_string();
    assert!(error.contains("header"), "{error}");

    let tagged = rendered(
        Message::new()
            .to("ada@example.com")
            .subject("News")
            .text("News")
            .tag("category", "news"),
    );
    let error = message(&tagged).expect_err("a tag can't be dropped").to_string();
    assert!(error.contains("tag"), "{error}");
}

#[laravel::test]
async fn the_password_reset_email_maps(_app: Application) {
    let reset = ResetPasswordEmail {
        url: "http://localhost:8000/admin/reset-password/abc?email=ada%40example.com".into(),
        token: "abc".into(),
    };
    let email = rendered(reset.build().expect("the reset message").to("ada@example.com"));
    let text = formatted(&email);
    assert!(text.contains("reset-password/abc"), "{text}");
}

#[laravel::test(app = app_without_smtp_variables)]
async fn the_application_starts_without_the_variables_and_names_the_first_one_a_send_misses(
    app: Application,
) -> laravel::Result<()> {
    let smtp = app.config().section::<Smtp>().clone();
    assert_eq!(smtp.port, 465);
    assert!(smtp.host.is_none() && smtp.username.is_none() && smtp.password.is_none());

    let error = mail::to("ada@example.com")
        .send(Message::new().subject("Hi").text("Hi"))
        .await
        .expect_err("nothing to send with");
    assert!(error.to_string().contains("MAIL_HOST"), "{error}");
    Ok(())
}

#[laravel::test(app = app_with_a_host)]
async fn a_missing_username_is_named(_app: Application) {
    let error = mail::to("ada@example.com")
        .send(Message::new().subject("Hi").text("Hi"))
        .await
        .expect_err("no username");
    assert!(error.to_string().contains("MAIL_USERNAME"), "{error}");
}

#[laravel::test(app = app_with_a_host_and_a_username)]
async fn a_missing_password_is_named(_app: Application) {
    let error = mail::to("ada@example.com")
        .send(Message::new().subject("Hi").text("Hi"))
        .await
        .expect_err("no password");
    assert!(error.to_string().contains("MAIL_PASSWORD"), "{error}");
}

#[laravel::test(app = app_without_smtp_variables)]
async fn the_log_mailer_still_sends_when_the_variables_are_missing(_app: Application) {
    mail::mailer("log")
        .to("ada@example.com")
        .send(Message::new().subject("Hi").text("Hi"))
        .await
        .expect("the log mailer needs no SMTP account");
}

#[laravel::test(app = app_with_a_server_that_hangs)]
async fn the_password_stays_out_of_debug_output_and_errors(app: Application) {
    let smtp = app.config().section::<Smtp>().clone();
    assert!(smtp.password.is_some());
    assert!(!format!("{smtp:?}").contains(PASSWORD), "{smtp:?}");
    assert!(!format!("{:?}", smtp.password).contains(PASSWORD));

    let error = mail::to("ada@example.com")
        .send(
            Message::new()
                .subject("Hi")
                .text("Hi")
                .attach(Attachment::from_bytes("pdf", "a.pdf")),
        )
        .await
        .expect_err("an attachment can't go by SMTP");
    assert!(!format!("{error:?} {error}").contains(PASSWORD));
}

#[laravel::test(app = app_with_a_server_that_hangs)]
async fn a_send_to_a_server_that_hangs_does_not_hold_the_request(_app: Application) {
    let started = Instant::now();
    mail::to("ada@example.com")
        .send(Message::new().subject("Hi").text("Hi"))
        .await
        .expect("the delivery runs on its own");
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
}

async fn ask_for_a_link(app: &Application, email: &str) -> TestResponse {
    app.post("/admin/forgot-password").json(json!({ "email": email })).await
}

async fn the_answers_match_for_a_known_admin_and_a_stranger(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    let started = Instant::now();
    let known = ask_for_a_link(&app, &admin.email).await;
    let known_took = started.elapsed();
    known.assert_redirect();

    use laravel::time::ToSpan;
    app.travel(2.minutes());
    let started = Instant::now();
    let stranger = ask_for_a_link(&app, "nobody@example.com").await;
    let stranger_took = started.elapsed();

    assert_eq!(stranger.status(), known.status());
    assert_eq!(stranger.header("location"), known.header("location"));
    assert!(
        known_took < Duration::from_secs(3),
        "a known admin waited {known_took:?}"
    );
    assert!(
        known_took.abs_diff(stranger_took) < Duration::from_millis(400),
        "{known_took:?} for an admin, {stranger_took:?} for a stranger"
    );
    Ok(())
}

#[laravel::test(app = app_with_a_server_that_hangs)]
async fn a_server_that_hangs_gives_the_reset_form_the_answer_it_always_gives(app: Application) -> laravel::Result<()> {
    the_answers_match_for_a_known_admin_and_a_stranger(app).await
}

#[laravel::test(app = app_without_smtp_variables)]
async fn a_mailer_without_an_account_gives_the_reset_form_the_answer_it_always_gives(
    app: Application,
) -> laravel::Result<()> {
    the_answers_match_for_a_known_admin_and_a_stranger(app).await
}
