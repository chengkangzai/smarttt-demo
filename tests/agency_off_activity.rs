//! Without `AGENCY_FEATURES` nothing of the activity log shows, runs or is read: its address answers 404, no menu item or
//! history shows, no page reads its table, every page runs the queries it ran before the log existed, and Ashween's
//! built CSS and JS are the bytes they were.

use std::sync::{Arc, Mutex};

use app::admin::resources::TourResource;
use app::models::{Feedback, Setting, Tour, User};
use halogen::testing::prelude::*;
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_logs_address_is_not_found_for_everyone(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    for address in [
        "/admin/activity",
        "/admin/activity?page=2",
        "/admin/activity?search=tours",
    ] {
        assert_eq!(
            app.get(address).acting_as(&admin).await.status().as_u16(),
            404,
            "{address}"
        );
        assert!(app.get(address).await.status().as_u16() >= 300, "{address} for a guest");
    }

    Ok(())
}

#[laravel::test]
async fn the_menu_and_a_records_page_have_no_activity(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let tour = Tour::factory().create().await?;

    let page = app.halogen().show::<TourResource>(tour.id).acting_as(&admin).await;
    let page = page.assert_halogen();
    assert!(page.prop("hasActivity").is_none());
    assert!(page.prop("activity").is_none());
    let menu = page.prop("panel.navigation").expect("a menu").to_string();
    assert!(!menu.contains("Activity"), "{menu}");

    Ok(())
}

/// What each page ran on `main` before the log: the number of queries on the second visit, which is what a visitor's
/// next view costs.
const QUERIES_ON_MAIN: [(&str, usize); 11] = [
    ("/", 5),
    ("/tours/search?q=Penang", 5),
    ("/tours/penang-getaway", 4),
    ("/admin", 4),
    ("/admin/tours", 5),
    ("/admin/tours/{tour}", 4),
    ("/admin/tours/{tour}/edit", 5),
    ("/admin/feedback", 3),
    ("/admin/feedback/{feedback}", 2),
    ("/admin/settings", 2),
    ("/admin/profile", 1),
];

#[laravel::test]
async fn ashweens_pages_run_the_queries_they_ran_before_and_never_read_the_log(
    app: Application,
) -> laravel::Result<()> {
    laravel::storage::fake("public")?;
    let admin = User::factory().admin().create().await?;
    Setting::factory().create().await?;
    let tour = create!(Tour::factory() { slug: "penang-getaway" }).await?;
    let feedback = Feedback::factory().create().await?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    db::listen(move |query| sink.lock().unwrap().push(query.sql.clone()));

    for (path, expected) in QUERIES_ON_MAIN {
        let path = path
            .replace("{tour}", &tour.id.to_string())
            .replace("{feedback}", &feedback.id.to_string());
        app.get(&path).acting_as(&admin).await.assert_ok();
        seen.lock().unwrap().clear();
        app.get(&path).acting_as(&admin).await.assert_ok();

        let sql = seen.lock().unwrap().clone();
        assert_eq!(sql.len(), expected, "{path}: {sql:#?}");
        assert!(
            !sql.iter().any(|statement| statement.contains("activity_log")),
            "{path}"
        );
    }

    Ok(())
}

/// The names of Ashween's built files hold a hash of their bytes, so the same names are the same bytes as on `main`.
/// A change that is meant to alter Ashween's assets updates them here.
#[test]
fn ashweens_built_css_and_js_are_the_bytes_they_were() {
    let dir = format!("{}/public/build", env!("CARGO_MANIFEST_DIR"));
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    let entry = &manifest["resources/js/app.ts"];

    assert_eq!(entry["file"], "assets/app-BCm5e728.js");
    assert_eq!(entry["css"], serde_json::json!(["assets/app-C5F79V1F.css"]));
}
