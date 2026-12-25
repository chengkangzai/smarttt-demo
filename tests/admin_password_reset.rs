use app::models::User;
use halogen::testing::prelude::*;
use laravel::auth::ResetPasswordEmail;
use laravel::hash;
use laravel::mail;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use laravel::url;
use serde_json::json;

async fn log_in(app: &Application, email: &str, password: &str) -> TestResponse {
    app.post("/admin/login")
        .json(json!({ "email": email, "password": password }))
        .await
}

async fn ask_for_a_link(app: &Application, email: &str) -> TestResponse {
    app.post("/admin/forgot-password").json(json!({ "email": email })).await
}

async fn set_password(app: &Application, email: &str, token: &str, password: &str) -> TestResponse {
    app.post("/admin/reset-password")
        .json(json!({
            "email": email,
            "token": token,
            "password": password,
            "password_confirmation": password,
        }))
        .await
}

#[laravel::test]
async fn the_login_page_links_to_the_forgotten_password_form(app: Application) {
    app.get("/admin/login")
        .await
        .assert_halogen()
        .equals("requestPasswordResetUrl", url::to("/admin/forgot-password"));
    app.get("/admin/forgot-password").await.assert_ok();
}

#[laravel::test]
async fn an_admin_sets_a_new_password_with_the_emailed_link_once(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let mail = mail::fake();

    ask_for_a_link(&app, &admin.email).await.assert_redirect();

    let emails = mail.queued::<ResetPasswordEmail>();
    assert_eq!(emails.len(), 1);
    assert!(emails[0].has_to(&admin.email));
    let ResetPasswordEmail { url, token } = emails[0].mailable();
    app.get(url).await.assert_halogen().equals("isExpired", false);

    set_password(&app, &admin.email, token, "a-new-passphrase-7")
        .await
        .assert_redirect_to("/admin/login");

    log_in(&app, &admin.email, "password").await.assert_unprocessable();
    log_in(&app, &admin.email, "a-new-passphrase-7")
        .await
        .assert_redirect_to("/admin");

    set_password(&app, &admin.email, token, "another-passphrase-8")
        .await
        .assert_unprocessable()
        .assert_invalid(&["email"]);
    let saved = User::find_or_fail(admin.id).await?;
    assert!(hash::check("a-new-passphrase-7", &saved.password).await);
    Ok(())
}

#[laravel::test]
async fn the_link_stops_working_after_60_minutes(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let mail = mail::fake();

    ask_for_a_link(&app, &admin.email).await.assert_redirect();
    let ResetPasswordEmail { url, token } = mail.queued::<ResetPasswordEmail>()[0].mailable().clone();

    app.travel(59.minutes());
    app.get(&url).await.assert_halogen().equals("isExpired", false);

    app.travel(2.minutes());
    app.get(&url).await.assert_halogen().equals("isExpired", true);
    set_password(&app, &admin.email, &token, "a-new-passphrase-7")
        .await
        .assert_unprocessable()
        .assert_invalid(&["email"]);
    let saved = User::find_or_fail(admin.id).await?;
    assert!(hash::check("password", &saved.password).await);
    Ok(())
}

#[laravel::test]
async fn an_unknown_address_and_a_non_admin_get_the_answer_of_a_known_admin_and_no_email(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let reader = User::factory().create().await?;
    let mail = mail::fake();

    let known = ask_for_a_link(&app, &admin.email).await;
    known.assert_redirect();
    assert_eq!(mail.queued::<ResetPasswordEmail>().len(), 1);

    // One link a minute and two requests a minute per network.
    for email in ["nobody@example.com", reader.email.as_str()] {
        app.travel(2.minutes());
        let answer = ask_for_a_link(&app, email).await;
        answer.assert_redirect();
        assert_eq!(answer.header("location"), known.header("location"));
        assert_eq!(answer.status(), known.status());
    }
    assert_eq!(
        mail.queued::<ResetPasswordEmail>().len(),
        1,
        "only the admin gets a link"
    );
    Ok(())
}
