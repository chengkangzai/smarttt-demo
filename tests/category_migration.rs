use laravel::db;
use laravel::testing::prelude::*;

const MIGRATION: &str = "2026_12_24_100001_name_the_tour_categories";

/// Makes `migrate` run the migration again. Its columns come from the migration before it, which has run.
async fn before_the_migration() -> laravel::Result<()> {
    db::query!("DELETE FROM migrations WHERE migration = {MIGRATION}")
        .delete()
        .await?;

    Ok(())
}

async fn tour(slug: &str, category: &str, deleted: bool) -> laravel::Result<()> {
    let deleted_at = deleted.then_some("2026-01-01 00:00:00");
    db::query!(
        "INSERT INTO tours (tour_code, name, slug, category, days, nights, countries, created_at, updated_at, deleted_at)
         VALUES ({slug}, {slug}, {slug}, {category}, 1, 0, '[]', NOW(), NOW(), {deleted_at})"
    )
    .insert()
    .await?;

    Ok(())
}

async fn category_of(slug: &str) -> laravel::Result<String> {
    Ok(db::query!("SELECT category FROM tours WHERE slug = {slug}")
        .scalar::<String>()
        .await?
        .expect("the tour"))
}

#[laravel::test]
async fn the_migration_names_the_old_categories_and_keeps_any_other_value(app: Application) -> laravel::Result<()> {
    before_the_migration().await?;
    for (slug, category, deleted) in [
        ("asia", "0", false),
        ("exotic", "1", false),
        ("europe", "2", false),
        ("southeast", "3", false),
        ("southeast-gone", "3", true),
        ("asia-gone", "0", true),
        ("local", "Local", false),
        ("odd", "7", false),
    ] {
        tour(slug, category, deleted).await?;
    }

    app.command("migrate").await.assert_successful();

    for (slug, expected) in [
        ("asia", "Asia"),
        ("exotic", "Exotic"),
        ("europe", "Europe"),
        ("southeast", "Southeast Asia"),
        ("southeast-gone", "Southeast Asia"),
        ("asia-gone", "Asia"),
        ("local", "Local"),
        ("odd", "7"),
    ] {
        assert_eq!(category_of(slug).await?, expected, "{slug}");
    }

    Ok(())
}

#[laravel::test]
async fn the_migration_gives_an_existing_settings_row_the_old_production_values(
    app: Application,
) -> laravel::Result<()> {
    before_the_migration().await?;
    db::query!(
        "INSERT INTO settings (site_name, company_phone, company_email, tour_categories, default_tour_days,
                               default_tour_nights, default_tour_active, created_at, updated_at)
         VALUES ('Ashween Travel', '1', 'a@example.com', '[]', 9, 9, FALSE, NOW(), NOW())"
    )
    .insert()
    .await?;

    app.command("migrate").await.assert_successful();

    let categories = db::query!("SELECT tour_categories FROM settings")
        .scalar::<String>()
        .await?
        .expect("the settings row");
    assert_eq!(
        serde_json::from_str::<Vec<String>>(&categories).unwrap(),
        ["Asia", "Exotic", "Europe", "Southeast Asia"]
    );
    let defaults = db::query!("SELECT default_tour_days, default_tour_nights, default_tour_active FROM settings")
        .select_one()
        .await?
        .expect("the settings row");
    assert_eq!(defaults.try_get::<i64>("default_tour_days")?, 3);
    assert_eq!(defaults.try_get::<i64>("default_tour_nights")?, 4);
    assert_eq!(defaults.try_get::<i64>("default_tour_active")?, 1);

    Ok(())
}
