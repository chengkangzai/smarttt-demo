use app::admin::pages::{Profile, ProfilePage};
use app::models::{Role, User};
use halogen::testing::prelude::*;
use laravel::hash;
use laravel::testing::prelude::*;
use serde_json::json;

async fn password_is(user: &User, password: &str) -> laravel::Result<bool> {
    let saved = User::find_or_fail(user.id).await?;

    Ok(hash::check(password, &saved.password).await)
}

#[laravel::test]
async fn an_admin_changes_their_name_and_nothing_else_about_their_account(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let panel = app.halogen();

    let page = panel.page::<ProfilePage>().acting_as(&admin).await.assert_halogen();
    page.equals("record.name", admin.name.as_str());
    let shown = serde_json::to_string(&page.page().props).unwrap();
    assert!(!shown.contains(r#""name":"email""#), "the email can be edited: {shown}");

    panel
        .submit::<ProfilePage>(FormData::new().set(Profile::name, "Ashween Admin"))
        .acting_as(&admin)
        .await
        .assert_redirect();

    let saved = User::find_or_fail(admin.id).await?;
    assert_eq!(saved.name, "Ashween Admin");
    assert_eq!(saved.email, admin.email);
    assert!(saved.role == Some(Role::SuperAdmin) && saved.email_verified_at.is_some());
    Ok(())
}

#[laravel::test]
async fn the_name_is_required_and_at_most_255_characters(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let panel = app.halogen();

    for name in ["", &"x".repeat(256)] {
        panel
            .submit::<ProfilePage>(FormData::new().set(Profile::name, name))
            .acting_as(&admin)
            .await
            .assert_unprocessable()
            .assert_invalid(&["name"]);
    }
    assert_eq!(User::find_or_fail(admin.id).await?.name, admin.name);

    panel
        .submit::<ProfilePage>(FormData::new().set(Profile::name, "x".repeat(255)))
        .acting_as(&admin)
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn an_admin_changes_the_password_with_the_current_one_and_a_wrong_one_is_refused(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.put("/admin/password")
        .acting_as(&admin)
        .json(json!({
            "current_password": "not the password",
            "password": "a-better-passphrase-9",
            "password_confirmation": "a-better-passphrase-9",
        }))
        .await
        .assert_invalid(&["current_password"]);
    assert!(password_is(&admin, "password").await?);

    app.put("/admin/password")
        .acting_as(&admin)
        .json(json!({
            "current_password": "password",
            "password": "a-better-passphrase-9",
            "password_confirmation": "a different one entirely",
        }))
        .await
        .assert_invalid(&["password"]);
    assert!(password_is(&admin, "password").await?);

    app.put("/admin/password")
        .acting_as(&admin)
        .json(json!({
            "current_password": "password",
            "password": "a-better-passphrase-9",
            "password_confirmation": "a-better-passphrase-9",
        }))
        .await
        .assert_redirect();
    assert!(password_is(&admin, "a-better-passphrase-9").await?);
    assert!(!password_is(&admin, "password").await?);
    Ok(())
}

#[laravel::test]
async fn the_profile_offers_no_email_change_second_factor_or_account_deletion(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    let page = app
        .halogen()
        .page::<ProfilePage>()
        .acting_as(&admin)
        .await
        .assert_halogen();
    let props = &page.page().props;
    let shown = serde_json::to_string(props).unwrap().to_lowercase();
    for absent in [
        "delete account",
        "two-factor",
        "second factor",
        "authenticator",
        "verify your email",
    ] {
        assert!(!shown.contains(absent), "the profile shows {absent}");
    }
    assert!(
        props["panel"]["userMenu"].to_string().contains("profile"),
        "{}",
        props["panel"]["userMenu"]
    );
    Ok(())
}

#[laravel::test]
async fn a_non_admin_cannot_use_the_profile_or_the_password_form(app: Application) -> laravel::Result<()> {
    let visitor = User::factory().create().await?;
    let panel = app.halogen();

    panel.page::<ProfilePage>().acting_as(&visitor).await.assert_forbidden();
    panel
        .submit::<ProfilePage>(FormData::new().set(Profile::name, "Sneaky"))
        .acting_as(&visitor)
        .await
        .assert_forbidden();
    app.put("/admin/password")
        .acting_as(&visitor)
        .json(json!({
            "current_password": "password",
            "password": "a-better-passphrase-9",
            "password_confirmation": "a-better-passphrase-9",
        }))
        .await
        .assert_forbidden();

    assert_eq!(User::find_or_fail(visitor.id).await?.name, visitor.name);
    assert!(password_is(&visitor, "password").await?);
    Ok(())
}
