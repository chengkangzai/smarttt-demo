//! Sign-ins are logged, with the demo's role buttons, which do not go through Halogen's login page, and a refusal of a
//! signed-in user is logged too.

use app::models::{ActivityEntry, Role, User};
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn entries_by(user: &User, event: &str) -> laravel::Result<Vec<Value>> {
    Ok(ActivityEntry::query()
        .get()
        .await?
        .iter()
        .map(|entry| serde_json::to_value(entry).expect("an entry is JSON"))
        .filter(|entry| entry["user_id"] == user.id && entry["event"] == event)
        .collect())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn signing_in_to_the_panel_is_logged_with_the_address(app: Application) -> laravel::Result<()> {
    let staff = User::factory().role(Role::Staff).create().await?;

    app.post("/admin/login")
        .json(json!({ "email": staff.email, "password": "password" }))
        .await
        .assert_redirect_to("/admin");

    let entries = entries_by(&staff, "logged_in").await?;
    assert_eq!(entries.len(), 1, "{entries:#?}");
    assert_eq!(entries[0]["changes"][0]["field"], "ip");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_failed_sign_in_is_not_logged_as_one(app: Application) -> laravel::Result<()> {
    let staff = User::factory().role(Role::Staff).create().await?;

    app.post("/admin/login")
        .json(json!({ "email": staff.email, "password": "not the password" }))
        .await
        .assert_unprocessable();

    assert!(entries_by(&staff, "logged_in").await?.is_empty());

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn each_of_the_demos_role_buttons_is_logged_as_a_sign_in(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();

    for (slug, role) in [
        ("super_admin", Role::SuperAdmin),
        ("manager", Role::Manager),
        ("staff", Role::Staff),
        ("customer", Role::Customer),
    ] {
        app.post(format!("/demo/sign-in/{slug}"))
            .await
            .assert_redirect_to("/admin");

        let account = User::query()
            .filter(User::role.eq(role))
            .first()
            .await?
            .expect("the demo account");
        let entries = entries_by(&account, "logged_in").await?;
        assert_eq!(entries.len(), 1, "{slug}: {entries:#?}");
        assert_eq!(entries[0]["panel"], "/admin", "{slug}");
    }

    Ok(())
}

/// Anyone may sign in to the demo as a manager and read the log, so it must not hold a visitor's address.
#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_demo_keeps_no_visitors_ip_address(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();

    for slug in ["super_admin", "manager", "staff", "customer"] {
        let signed_in = app.post(format!("/demo/sign-in/{slug}")).await;
        app.get("/admin/users/create").with_cookies_from(&signed_in).await;
        app.post("/admin/logout").with_cookies_from(&signed_in).await;
    }
    // The ways that Halogen would note an address are closed on the demo: its own login and the password reset.
    let manager = User::query()
        .filter(User::role.eq(Role::Manager))
        .first_or_fail()
        .await?;
    app.post("/admin/login")
        .json(json!({ "email": manager.email, "password": "password" }))
        .await;
    app.post("/admin/forgot-password")
        .json(json!({ "email": manager.email }))
        .await;

    let entries = ActivityEntry::query().get().await?;
    let events: std::collections::BTreeSet<&str> = entries.iter().map(|entry| entry.event.as_str()).collect();
    assert!(
        events.is_superset(&["authorization_denied", "logged_in", "logged_out"].into()),
        "{events:?}"
    );
    for entry in &entries {
        let text = serde_json::to_string(entry)?;
        assert!(!text.contains("\"ip\"") && !text.contains("127.0.0.1"), "{text}");
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn being_refused_a_page_is_logged_under_the_person_who_asked(app: Application) -> laravel::Result<()> {
    let staff = User::factory().role(Role::Staff).create().await?;

    app.get("/admin/activity").acting_as(&staff).await.assert_forbidden();

    let entries = entries_by(&staff, "authorization_denied").await?;
    assert_eq!(entries.len(), 1, "{entries:#?}");

    Ok(())
}

#[laravel::test]
async fn ashween_logs_no_sign_in(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.post("/admin/login")
        .json(json!({ "email": admin.email, "password": "password" }))
        .await
        .assert_redirect_to("/admin");

    assert!(ActivityEntry::query().get().await?.is_empty());

    Ok(())
}
