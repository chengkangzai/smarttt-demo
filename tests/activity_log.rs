//! The panel's activity log: it writes with `AGENCY_FEATURES` on, and writes nothing with it off.

use app::admin::resources::TourResource;
use app::models::{ActivityEntry, Role, Setting, Tour, User};
use halogen::testing::prelude::*;
use laravel::db::Json;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

pub async fn entries() -> laravel::Result<Vec<Value>> {
    ActivityEntry::query()
        .get()
        .await?
        .iter()
        .map(|entry| Ok(serde_json::to_value(entry)?))
        .collect()
}

/// A tour that the settings allow, and the Edit form's save with a new name.
async fn rename(app: &Application, user: &User, name: &str) -> laravel::Result<Tour> {
    create!(Setting::factory() { tour_categories: Json(vec!["Asia".to_string()]) }).await?;
    let tour = create!(Tour::factory() {
        category: "Asia",
        thumbnail_path: "tours/thumbnails/a.jpg".to_string(),
        itinerary_path: "tours/itineraries/a.pdf".to_string(),
    })
    .await?;
    let panel = app.halogen();
    let edit = panel
        .edit::<TourResource>(tour.id)
        .acting_as(user)
        .await
        .assert_halogen()
        .resource::<TourResource>();
    panel
        .update::<TourResource>(tour.id, edit.submitted().set(Tour::name, name))
        .acting_as(user)
        .await
        .assert_redirect();

    Ok(tour)
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn with_agency_features_a_rename_is_logged_with_the_person_and_both_values(
    app: Application,
) -> laravel::Result<()> {
    let staff = User::factory().role(Role::Staff).create().await?;
    let tour = rename(&app, &staff, "Penang Island").await?;

    let entries = entries().await?;
    assert_eq!(entries.len(), 1, "{entries:#?}");
    let entry = &entries[0];
    assert_eq!(entry["event"], "updated");
    assert_eq!(entry["resource"], "tours");
    assert_eq!(entry["record_key"], tour.id.to_string());
    assert_eq!(entry["user_id"], staff.id);
    let changes = entry["changes"].to_string();
    assert!(changes.contains(&tour.name), "the old name: {changes}");
    assert!(changes.contains("Penang Island"), "the new name: {changes}");

    Ok(())
}

#[laravel::test]
async fn without_agency_features_nothing_is_written(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    rename(&app, &admin, "Penang Island").await?;

    assert_eq!(entries().await?.len(), 0);

    Ok(())
}
