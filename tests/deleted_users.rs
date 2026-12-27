//! A deleted user is as good as gone to the panel, while the row stays so that an admin can restore it.

use app::admin::resources::UserResource;
use app::models::{Role, User};
use halogen::action::DeleteAction;
use halogen::testing::prelude::*;
use laravel::auth::ResetPasswordEmail;
use laravel::mail;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::json;

async fn log_in(app: &Application, email: &str) -> TestResponse {
    app.post("/admin/login")
        .json(json!({ "email": email, "password": "password" }))
        .await
}

async fn ask_for_a_link(app: &Application, email: &str) -> TestResponse {
    app.post("/admin/forgot-password").json(json!({ "email": email })).await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_deleted_user_cannot_sign_in(app: Application) -> laravel::Result<()> {
    let user = User::factory().role(Role::Manager).create().await?;
    log_in(&app, &user.email).await.assert_redirect_to("/admin");

    let gone = User::factory().role(Role::Manager).deleted().create().await?;
    log_in(&app, &gone.email).await.assert_unprocessable();
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn deleting_a_user_signs_them_out_where_they_are_signed_in(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let user = User::factory().role(Role::Manager).create().await?;

    let session = log_in(&app, &user.email).await;
    session.assert_redirect_to("/admin");
    app.get("/admin").with_cookies_from(&session).await.assert_ok();

    app.halogen()
        .call_action::<UserResource, DeleteAction>(user.id, ())
        .acting_as(&admin)
        .await;
    assert!(User::find_or_fail(user.id).await?.deleted_at.is_some());

    app.get("/admin")
        .with_cookies_from(&session)
        .await
        .assert_redirect_to("/admin/login");
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_deleted_user_gets_no_reset_email_and_the_form_answers_as_ever(app: Application) -> laravel::Result<()> {
    let user = User::factory().role(Role::Manager).create().await?;
    let gone = User::factory().role(Role::Manager).deleted().create().await?;
    let mail = mail::fake();

    let known = ask_for_a_link(&app, &user.email).await;
    known.assert_redirect();
    assert_eq!(mail.queued::<ResetPasswordEmail>().len(), 1);

    app.travel(2.minutes());
    let answer = ask_for_a_link(&app, &gone.email).await;
    answer.assert_redirect();
    assert_eq!(answer.header("location"), known.header("location"));
    assert_eq!(answer.status(), known.status());
    assert_eq!(
        mail.queued::<ResetPasswordEmail>().len(),
        1,
        "only the user who is not deleted"
    );
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn an_email_held_by_a_deleted_user_is_a_validation_error_not_a_server_error(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    create!(User::factory().deleted() { email: "held@example.com" }).await?;
    let other = create!(User::factory().role(Role::Staff) { email: "other@example.com" }).await?;
    let panel = app.halogen();

    panel
        .store_raw::<UserResource>(json!({
            "name": "Mei", "email": "held@example.com", "role": "staff", "password": "a-long-password",
        }))
        .acting_as(&admin)
        .await
        .assert_unprocessable()
        .assert_invalid(&["email"]);
    panel
        .update_raw::<UserResource>(
            other.id,
            json!({"name": "Other", "email": "held@example.com", "role": "staff"}),
        )
        .acting_as(&admin)
        .await
        .assert_unprocessable()
        .assert_invalid(&["email"]);
    assert_eq!(User::find_or_fail(other.id).await?.email, "other@example.com");
    Ok(())
}
