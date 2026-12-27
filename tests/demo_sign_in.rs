//! The demo's buttons sign a visitor in as one role, with no password, and only when `DEMO_MODE` is on.

use app::models::{Role, User};
use laravel::db;
use laravel::prelude::*;
use laravel::storage;
use laravel::testing::prelude::*;

/// A demo whose sessions live in the database, so a test can see a session id change or go away.
fn demo_with_database_sessions() -> Application {
    app::testing::configure()
        .with_env("AGENCY_FEATURES", "true")
        .with_env("DEMO_MODE", "true")
        .with_env("SESSION_DRIVER", "database")
        .create()
}

async fn session_ids() -> laravel::Result<Vec<String>> {
    db::table("sessions").pluck("id").await
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn each_button_opens_the_panel_of_its_role(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();

    for (role, settings, users) in [
        ("super_admin", 200, 200),
        ("manager", 200, 200),
        ("staff", 403, 200),
        ("customer", 403, 403),
    ] {
        let signed_in = app.post(format!("/demo/sign-in/{role}")).await;
        signed_in.assert_redirect_to("/admin");

        app.get("/admin").with_cookies_from(&signed_in).await.assert_ok();
        app.get("/admin/settings")
            .with_cookies_from(&signed_in)
            .await
            .assert_status(settings);
        app.get("/admin/users")
            .with_cookies_from(&signed_in)
            .await
            .assert_status(users);
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_button_signs_in_the_demo_account_of_the_role(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();
    let staff = User::query().filter(User::role.eq(Role::Staff)).first().await?.unwrap();

    let signed_in = app.post("/demo/sign-in/staff").await;

    app.get("/admin")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok()
        .assert_see(&staff.name);

    Ok(())
}

#[laravel::test]
async fn without_demo_mode_the_route_is_not_found(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;

    for role in ["super_admin", "manager", "staff", "customer"] {
        app.post(format!("/demo/sign-in/{role}")).await.assert_not_found();
    }
    app.get("/demo/roles").await.assert_not_found();
    app.get("/admin").await.assert_redirect();
    assert_eq!(User::query().count().await?, 1);
    assert!(user.deleted_at.is_none());

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn an_unknown_role_is_not_found(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();

    for role in ["admin", "owner", "Staff", "super-admin", "1"] {
        app.post(format!("/demo/sign-in/{role}")).await.assert_not_found();
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_request_from_another_site_without_the_token_is_refused(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();

    app.post("/demo/sign-in/super_admin")
        .header("sec-fetch-site", "cross-site")
        .await
        .assert_status(403);
    app.get("/demo/sign-in/super_admin").await.assert_status(405);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_eleventh_sign_in_in_a_minute_is_refused(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();

    for _ in 0..10 {
        app.post("/demo/sign-in/customer").await.assert_redirect();
    }

    app.post("/demo/sign-in/customer").await.assert_status(429);

    Ok(())
}

#[laravel::test(app = demo_with_database_sessions)]
async fn signing_in_changes_the_session_id(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();

    let visit = app.get("/").await;
    let before = session_ids().await?;
    assert_eq!(before.len(), 1);

    app.post("/demo/sign-in/manager")
        .with_cookies_from(&visit)
        .await
        .assert_redirect();

    let after = session_ids().await?;
    assert_eq!(after.len(), 1);
    assert_ne!(after, before);

    Ok(())
}

#[laravel::test(app = demo_with_database_sessions)]
async fn a_reset_signs_everyone_out(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();
    let signed_in = app.post("/demo/sign-in/super_admin").await;
    app.get("/admin").with_cookies_from(&signed_in).await.assert_ok();
    assert_eq!(session_ids().await?.len(), 1);

    app.command("demo:reset").await.assert_successful();

    assert!(session_ids().await?.is_empty());
    app.get("/admin")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect_to("/admin/login");

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_demo_accounts_have_no_password_to_try(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();

    for user in User::query().get().await? {
        assert!(!laravel::hash::check("", user.password.as_str()).await);
        assert!(!laravel::hash::check("password", user.password.as_str()).await);
    }

    Ok(())
}
