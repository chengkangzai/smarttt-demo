//! The demo sends no email, whatever `MAIL_MAILER` says.

use laravel::testing::prelude::*;

fn app_with_mailer(mailer: &str, demo: &str) -> Application {
    app::testing::configure()
        .with_env("AGENCY_FEATURES", "true")
        .with_env("DEMO_MODE", demo)
        .with_env("MAIL_MAILER", mailer)
        .with_env("MAIL_HOST", "smtp.example.com")
        .create()
}

fn smtp_demo() -> Application {
    app_with_mailer("smtp", "true")
}

fn resend_demo() -> Application {
    app_with_mailer("resend", "true")
}

fn smtp_site() -> Application {
    app_with_mailer("smtp", "false")
}

#[laravel::test(app = smtp_demo)]
async fn the_demo_logs_mail_instead_of_sending_it_over_smtp(_app: Application) {
    assert_eq!(laravel::config().mail.default, "log");
}

#[laravel::test(app = resend_demo)]
async fn the_demo_logs_mail_instead_of_sending_it_with_any_other_mailer(_app: Application) {
    assert_eq!(laravel::config().mail.default, "log");
}

#[laravel::test(app = smtp_site)]
async fn without_demo_mode_the_mailer_is_left_alone(_app: Application) {
    assert_eq!(laravel::config().mail.default, "smtp");
}
