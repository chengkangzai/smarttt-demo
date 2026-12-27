//! Without `AGENCY_FEATURES` nothing of bookings and payments shows, runs or is read: the new addresses answer 404,
//! no page of Ashween or its panel reads the tables, the settings page has no deposit, and the built CSS and JS of
//! Ashween hold nothing of them.

use std::sync::{Arc, Mutex};

use app::models::{Booking, Package, Tour, User};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn the_addresses_of_bookings_are_not_found_for_everyone(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let booking = Booking::factory().create().await?;

    for address in [
        "/admin/bookings".to_string(),
        "/admin/bookings/create".to_string(),
        format!("/admin/bookings/{}", booking.id),
        format!("/admin/bookings/{}/edit", booking.id),
        "/admin/booking-guests".to_string(),
        "/admin/payments".to_string(),
        format!("/bookings/{}/invoice.pdf", booking.id),
        "/payments/1/receipt.pdf".to_string(),
    ] {
        assert_eq!(
            app.get(&address).acting_as(&admin).await.status().as_u16(),
            404,
            "{address}"
        );
        assert!(
            app.get(&address).await.status().as_u16() >= 300,
            "{address} for a guest"
        );
    }

    Ok(())
}

#[laravel::test]
async fn a_request_that_skips_the_screen_makes_nothing(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let tour = Tour::factory().create().await?;
    let package = create!(Package::factory() { tour: &tour }).await?;

    let response = app
        .post("/admin/bookings")
        .json(
            json!({"package_id": package.id, "contact_name": "Lim", "contact_phone": "+60 12-555 0101", "guests": []}),
        )
        .acting_as(&admin)
        .await;

    assert!(matches!(response.status().as_u16(), 403..=405), "{}", response.status());
    assert_eq!(Booking::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn no_page_of_ashween_or_its_panel_reads_the_booking_tables(app: Application) -> laravel::Result<()> {
    laravel::storage::fake("public")?;
    let admin = User::factory().admin().create().await?;
    create!(Tour::factory() { slug: "penang-getaway" }).await?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    db::listen(move |query| sink.lock().unwrap().push(query.sql.clone()));

    for path in [
        "/",
        "/tours/search?q=Penang",
        "/tours/penang-getaway",
        "/admin",
        "/admin/tours",
        "/admin/feedback",
        "/admin/settings",
        "/admin/profile",
    ] {
        app.get(path).acting_as(&admin).await.assert_ok();
    }

    let sql = seen.lock().unwrap().clone();
    for table in ["bookings", "booking_guests", "payments"] {
        let touching: Vec<&String> = sql.iter().filter(|statement| statement.contains(table)).collect();
        assert!(touching.is_empty(), "a page reads {table}: {touching:#?}");
    }

    Ok(())
}

#[test]
fn ashweens_built_css_and_js_hold_nothing_of_the_bookings() {
    let dir = format!("{}/public/build", env!("CARGO_MANIFEST_DIR"));
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    let read = |entry: &str| -> String {
        let entry = &manifest[entry];
        std::iter::once(entry["file"].as_str().unwrap())
            .chain(
                entry["css"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|file| file.as_str().unwrap()),
            )
            .map(|file| std::fs::read_to_string(format!("{dir}/{file}")).unwrap())
            .collect()
    };

    let ashween = read("resources/js/app.ts");
    for selector in ["departure-book", "fare-sold-out", "Sold out"] {
        assert!(!ashween.contains(selector), "Ashween's bundle holds {selector}");
    }
    assert!(
        read("resources/js/smarttt.ts").contains("fare-sold-out"),
        "the demo's stylesheet has them"
    );
}
