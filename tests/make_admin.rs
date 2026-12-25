use app::models::{Role, User};
use laravel::hash;
use laravel::model::create;
use laravel::testing::prelude::*;

const PASSWORD: &str = "a-long-enough-secret";

fn app_with_password() -> Application {
    app::testing::configure().with_env("ADMIN_PASSWORD", PASSWORD).create()
}

async fn user_with(email: &str) -> laravel::Result<Option<User>> {
    User::query().filter(User::email.eq(email)).first().await
}

#[laravel::test(app = app_with_password)]
async fn a_new_verified_admin_is_made_from_the_environment_password(app: Application) -> laravel::Result<()> {
    app.command_args(["user:make-admin", "--name", "Mei Ling", "--email", "mei@example.com"])
        .await
        .assert_successful()
        .assert_output_missing(PASSWORD)
        .assert_error_output_missing(PASSWORD);

    let mei = user_with("mei@example.com").await?.expect("the admin was created");
    assert_eq!(mei.name, "Mei Ling");
    assert_eq!(mei.role, Some(Role::SuperAdmin));
    assert!(mei.email_verified_at.is_some());
    assert!(hash::check(PASSWORD, &mei.password).await);
    Ok(())
}

#[laravel::test]
async fn without_the_environment_the_password_is_asked_for_and_hidden(app: Application) -> laravel::Result<()> {
    app.command_args(["user:make-admin", "--name", "Mei Ling", "--email", "mei@example.com"])
        .expects_password("Password", PASSWORD)
        .await
        .assert_successful()
        .assert_output_missing(PASSWORD)
        .assert_error_output_missing(PASSWORD);

    let mei = user_with("mei@example.com").await?.expect("the admin was created");
    assert!(hash::check(PASSWORD, &mei.password).await);
    Ok(())
}

#[laravel::test]
async fn a_short_password_is_refused_and_nobody_is_created(app: Application) -> laravel::Result<()> {
    app.command_args(["user:make-admin", "--name", "Mei Ling", "--email", "mei@example.com"])
        .expects_password("Password", "elevenchars")
        .await
        .assert_failed()
        .assert_error_output_contains("12 characters");

    assert!(user_with("mei@example.com").await?.is_none());
    Ok(())
}

#[laravel::test]
async fn an_existing_user_is_promoted_and_verified_and_keeps_their_password(app: Application) -> laravel::Result<()> {
    let user = create!(User {
        name: "Mei Ling",
        email: "mei@example.com",
        password: "old-password-here",
        email_verified_at: None::<laravel::time::Timestamp>
    })
    .await?;

    app.command_args(["user:make-admin", "--name", "Mei Ling", "--email", "mei@example.com"])
        .await
        .assert_successful();

    let mei = user_with("mei@example.com").await?.expect("still there");
    assert_eq!(mei.id, user.id);
    assert_eq!(mei.role, Some(Role::SuperAdmin));
    assert!(mei.email_verified_at.is_some());
    assert!(hash::check("old-password-here", &mei.password).await);
    assert_eq!(User::query().count().await?, 1);
    Ok(())
}

#[laravel::test]
async fn a_deleted_user_is_not_made_an_admin_who_cannot_sign_in(app: Application) -> laravel::Result<()> {
    let user = User::factory().deleted().create().await?;

    app.command_args(["user:make-admin", "--name", "Mei Ling", "--email", &user.email])
        .await
        .assert_failed()
        .assert_error_output_contains("deleted");

    let saved = User::find_or_fail(user.id).await?;
    assert_eq!(saved.role, None);
    assert!(saved.deleted_at.is_some());
    Ok(())
}
