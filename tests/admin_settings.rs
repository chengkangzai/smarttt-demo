use app::admin::pages::{SettingsPage, SiteSettings};
use app::models::{Setting, Tour, User};
use halogen::testing::prelude::*;
use laravel::db::Json;
use laravel::model::create;
use laravel::testing::prelude::*;

fn settings_form() -> FormData<SiteSettings> {
    FormData::new()
        .set(SiteSettings::site_name, "Smart TT")
        .set(SiteSettings::company_phone, "+60 12 345 6789")
        .set(SiteSettings::company_email, "hello@example.com")
        .set(SiteSettings::default_language, "en")
        .set(SiteSettings::multi_language_enable, true)
        .set(SiteSettings::whatsapp_enable, true)
        .set(SiteSettings::whatsapp_link, "https://wa.me/60123456789")
        .set(
            SiteSettings::tour_categories,
            categories(&["Asia", "Exotic", "Europe", "Southeast Asia"]),
        )
        .set(SiteSettings::default_tour_days, 3)
        .set(SiteSettings::default_tour_nights, 4)
        .set(SiteSettings::default_tour_active, true)
        .set(SiteSettings::deposit_per_guest_sen, 20_000)
}

fn categories(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[laravel::test]
async fn an_admin_changes_the_phone_number_of_the_single_settings_row(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let row = create!(Setting::factory() { company_phone: "+60 1 111 1111" }).await?;

    app.halogen()
        .page::<SettingsPage>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .equals("record.company_phone", "+60 1 111 1111");
    app.halogen()
        .submit::<SettingsPage>(settings_form())
        .acting_as(&admin)
        .await
        .assert_redirect();

    let saved = Setting::current().await?;
    assert_eq!(saved.id, row.id);
    assert_eq!(saved.company_phone, "+60 12 345 6789");
    assert!(saved.whatsapp_enable);
    assert_eq!(saved.whatsapp_link, "https://wa.me/60123456789");
    assert_eq!(Setting::query().count().await?, 1);
    Ok(())
}

#[laravel::test]
async fn saving_without_a_row_creates_the_only_row(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.halogen()
        .submit::<SettingsPage>(settings_form())
        .acting_as(&admin)
        .await
        .assert_redirect();
    app.halogen()
        .submit::<SettingsPage>(settings_form().set(SiteSettings::company_phone, "+60 9"))
        .acting_as(&admin)
        .await
        .assert_redirect();

    assert_eq!(Setting::query().count().await?, 1);
    assert_eq!(Setting::current().await?.company_phone, "+60 9");
    Ok(())
}

#[laravel::test]
async fn social_links_must_be_https_and_the_language_one_of_the_list(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let row = create!(Setting::factory() { company_phone: "unchanged" }).await?;
    let panel = app.halogen();

    for (form, field) in [
        (
            settings_form().set(SiteSettings::whatsapp_link, "http://wa.me/60123456789"),
            "whatsapp_link",
        ),
        (
            settings_form().set(SiteSettings::facebook_link, "javascript:alert(1)"),
            "facebook_link",
        ),
        (
            settings_form().set(SiteSettings::instagram_link, "not a url"),
            "instagram_link",
        ),
        (
            settings_form().set(SiteSettings::twitter_link, "ftp://example.com/x"),
            "twitter_link",
        ),
        (
            settings_form().set(SiteSettings::default_language, "fr"),
            "default_language",
        ),
        (
            settings_form().set(SiteSettings::company_email, "nope"),
            "company_email",
        ),
        (settings_form().set(SiteSettings::site_name, ""), "site_name"),
    ] {
        panel
            .submit::<SettingsPage>(form)
            .acting_as(&admin)
            .await
            .assert_unprocessable()
            .assert_invalid(&[field]);
    }
    assert_eq!(Setting::find_or_fail(row.id).await?.company_phone, "unchanged");
    Ok(())
}

#[laravel::test]
async fn a_non_admin_cannot_open_or_save_the_settings(app: Application) -> laravel::Result<()> {
    let visitor = User::factory().create().await?;

    app.halogen()
        .page::<SettingsPage>()
        .acting_as(&visitor)
        .await
        .assert_forbidden();
    app.halogen()
        .submit::<SettingsPage>(settings_form())
        .acting_as(&visitor)
        .await
        .assert_forbidden();
    assert_eq!(Setting::query().count().await?, 0);
    Ok(())
}

#[laravel::test]
async fn an_address_longer_than_the_column_is_refused(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.halogen()
        .submit::<SettingsPage>(settings_form().set(SiteSettings::company_address, "a".repeat(256)))
        .acting_as(&admin)
        .await
        .assert_unprocessable()
        .assert_invalid(&["company_address"]);
    app.halogen()
        .submit::<SettingsPage>(settings_form().set(SiteSettings::company_address, "a".repeat(255)))
        .acting_as(&admin)
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn an_admin_edits_the_categories_and_what_a_new_tour_starts_with(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    create!(Setting::factory() { tour_categories: Json(categories(&["Asia"])) }).await?;
    let panel = app.halogen();

    panel
        .page::<SettingsPage>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .equals("record.tour_categories", ["Asia"])
        .equals("record.default_tour_days", 3);
    panel
        .submit::<SettingsPage>(
            settings_form()
                .set(SiteSettings::tour_categories, categories(&["Asia", "Local"]))
                .set(SiteSettings::default_tour_days, 5)
                .set(SiteSettings::default_tour_nights, 0)
                .set(SiteSettings::default_tour_active, false),
        )
        .acting_as(&admin)
        .await
        .assert_redirect();

    let saved = Setting::current().await?;
    assert_eq!(saved.tour_categories.0, ["Asia", "Local"]);
    assert_eq!(
        (
            saved.default_tour_days,
            saved.default_tour_nights,
            saved.default_tour_active
        ),
        (5, 0, false)
    );
    Ok(())
}

#[laravel::test]
async fn the_categories_need_one_distinct_name_each(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let row = create!(Setting::factory() { company_phone: "unchanged" }).await?;
    let panel = app.halogen();

    for (form, field) in [
        (
            settings_form().set(SiteSettings::tour_categories, categories(&[])),
            "tour_categories",
        ),
        (
            settings_form().set(SiteSettings::tour_categories, categories(&["Asia", "Asia"])),
            "tour_categories",
        ),
        (
            settings_form().set(SiteSettings::tour_categories, categories(&["Asia", "  "])),
            "tour_categories.1",
        ),
        (
            settings_form().set(SiteSettings::tour_categories, vec!["x".repeat(256)]),
            "tour_categories.0",
        ),
    ] {
        panel
            .submit::<SettingsPage>(form)
            .acting_as(&admin)
            .await
            .assert_unprocessable()
            .assert_invalid(&[field]);
    }
    assert_eq!(Setting::find_or_fail(row.id).await?.company_phone, "unchanged");

    panel
        .submit::<SettingsPage>(settings_form().set(SiteSettings::tour_categories, vec!["x".repeat(255)]))
        .acting_as(&admin)
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn a_category_that_a_tour_uses_cannot_be_removed_but_an_unused_one_can(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    create!(Setting::factory() {
        company_phone: "unchanged",
        tour_categories: Json(categories(&["Asia", "Local", "Exotic", "Spare"])),
    })
    .await?;
    create!(Tour::factory() { category: "Local" }).await?;
    create!(Tour::factory().deleted() { category: "Exotic" }).await?;
    let panel = app.halogen();

    // Local is used by a live tour, and Exotic only by a deleted one.
    for (kept, removed) in [
        (["Asia", "Exotic", "Spare"], "Local"),
        (["Asia", "Local", "Spare"], "Exotic"),
    ] {
        panel
            .submit::<SettingsPage>(
                settings_form()
                    .set(SiteSettings::company_phone, "changed")
                    .set(SiteSettings::tour_categories, categories(&kept)),
            )
            .acting_as(&admin)
            .await
            .assert_unprocessable()
            .assert_invalid_messages(&[("tour_categories", removed)]);
    }
    let unchanged = Setting::current().await?;
    assert_eq!(unchanged.company_phone, "unchanged");
    assert_eq!(unchanged.tour_categories.0, ["Asia", "Local", "Exotic", "Spare"]);

    panel
        .submit::<SettingsPage>(
            settings_form().set(SiteSettings::tour_categories, categories(&["Asia", "Local", "Exotic"])),
        )
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert_eq!(Setting::current().await?.tour_categories.0, ["Asia", "Local", "Exotic"]);
    Ok(())
}
