//! "Deposit per guest" is a site setting: RM 200 until it is changed, typed in ringgit and held in sen.

use app::admin::pages::SettingsPage;
use app::models::{Role, Setting, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

/// The settings form as the browser sends it, with the deposit as typed.
fn save(app: &Application, user: &User, deposit: serde_json::Value) -> laravel::testing::TestRequest {
    app.patch(app.halogen().page_url::<SettingsPage>())
        .json(json!({
            "site_name": "Smart TT",
            "company_phone": "+60 3-5550 0100",
            "company_email": "hello@example.com",
            "default_language": "en",
            "multi_language_enable": true,
            "tour_categories": ["Asia"],
            "default_tour_days": 3,
            "default_tour_nights": 4,
            "default_tour_active": true,
            "deposit_per_guest_sen": deposit,
        }))
        .acting_as(user)
}

#[laravel::test]
async fn a_manager_sees_two_hundred_ringgit_and_changes_it(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    create!(Setting::factory() { site_name: "Smart TT", company_phone: "+60 3-5550 0100", company_email: "hello@example.com" }).await?;

    app.halogen()
        .page::<SettingsPage>()
        .acting_as(&manager)
        .await
        .assert_halogen()
        .equals("record.deposit_per_guest_sen", 200);

    save(&app, &manager, json!("250.50")).await;
    assert_eq!(Setting::current().await?.deposit_per_guest_sen, 25_050);

    Ok(())
}

#[laravel::test]
async fn a_deposit_that_is_not_an_amount_is_refused_with_the_reason(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    create!(Setting::factory() { site_name: "Smart TT", company_phone: "+60 3-5550 0100", company_email: "hello@example.com" }).await?;

    for (typed, reason) in [
        ("-5", "can't be negative"),
        ("abc", "Enter an amount"),
        ("1.234", "two decimals"),
    ] {
        let response = save(&app, &manager, json!(typed)).await;
        response.assert_unprocessable();
        assert!(response.text().contains(reason), "{typed}: {}", response.text());
    }
    assert_eq!(Setting::current().await?.deposit_per_guest_sen, 20_000);

    Ok(())
}
