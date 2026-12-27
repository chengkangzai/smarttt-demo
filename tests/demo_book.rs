//! The tour page of the demo offers "Book" on each departure that has a seat and says "Sold out" for a price that has
//! none, in three languages. A guest who presses Book signs in, and the form opens with that departure chosen.

use std::sync::{Arc, Mutex};

use app::models::{Booking, BookingGuest, Package, PackagePrice, Tour};
use laravel::db::{self, values};
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, civil};

/// The sample content stays out: the demo thinks it was reset a moment ago, and the tests make their own tours.
async fn quiet_demo(app: &Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.travel_to("2027-01-20T04:00:00Z".parse::<Timestamp>().unwrap());
    db::table("demo_resets")
        .insert(values! { reset_at: laravel::now().timestamp() })
        .await?;

    Ok(())
}

async fn tour() -> laravel::Result<Tour> {
    create!(Tour::factory() { name: "Penang Getaway", slug: "penang-getaway" }).await
}

/// A departure of `tour` on `day` with a price for each of `(name, seats)`, at RM 1,000.
async fn depart(
    tour: &Tour,
    day: civil::Date,
    prices: &[(&str, u32)],
) -> laravel::Result<(Package, Vec<PackagePrice>)> {
    let package = create!(Package::factory() { tour, departs_on: day }).await?;
    let mut made = Vec::new();
    for &(name, seats) in prices {
        made.push(create!(PackagePrice::factory() { package: &package, name, seats, price_sen: 100_000_u32 }).await?);
    }

    Ok((package, made))
}

async fn book(package: &Package, price: &PackagePrice, guests: usize, deleted: bool) -> laravel::Result<Booking> {
    let booking = if deleted {
        create!(Booking::factory().deleted() { package }).await?
    } else {
        create!(Booking::factory() { package }).await?
    };
    for _ in 0..guests {
        create!(BookingGuest::factory() { booking: &booking, package_price: price, price_sen: 100_000_u32 }).await?;
    }

    Ok(booking)
}

fn book_link(package: &Package) -> String {
    format!("/admin/bookings/create?fill[package_id]={}", package.id)
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_departure_with_a_seat_has_book_and_a_price_without_one_says_sold_out(
    app: Application,
) -> laravel::Result<()> {
    quiet_demo(&app).await?;
    let tour = tour().await?;
    let (open, open_prices) = depart(&tour, civil::date(2027, 2, 4), &[("Adult", 2), ("Child", 1)]).await?;
    let (full, full_prices) = depart(&tour, civil::date(2027, 3, 4), &[("Adult", 1), ("Child", 1)]).await?;
    let (freed, freed_prices) = depart(&tour, civil::date(2027, 4, 4), &[("Adult", 1)]).await?;
    book(&open, &open_prices[1], 1, false).await?; // Child sold out; Adult has both seats
    book(&full, &full_prices[0], 1, false).await?;
    book(&full, &full_prices[1], 1, false).await?;
    book(&freed, &freed_prices[0], 1, true).await?; // a deleted booking holds no seat

    let page = app.get("/tours/penang-getaway").await;
    page.assert_ok();
    let html = page.text();

    let section = |package: &Package| {
        let marker = format!("data-package=\"{}\"", package.id);
        let start = html
            .find(&marker)
            .unwrap_or_else(|| panic!("no departure {}", package.id));
        let end = html[start..].find("</li>").map(|end| start + end).unwrap_or(html.len());
        html[start..end].to_string()
    };

    let open_html = section(&open);
    assert!(open_html.contains("Book"), "{open_html}");
    assert!(
        open_html.contains(&format!(
            "href=\"/admin/bookings/create?fill%5Bpackage_id%5D={}\"",
            open.id
        )),
        "the link keeps to the visitor's host: {open_html}"
    );
    assert!(
        open_html.contains(&book_link(&open).replace('[', "%5B").replace(']', "%5D"))
            || open_html.contains(&book_link(&open)),
        "{open_html}"
    );
    assert_eq!(
        open_html.matches("Sold out").count(),
        1,
        "only Child is sold out: {open_html}"
    );

    let full_html = section(&full);
    assert!(
        !full_html.contains(">Book<"),
        "a departure with nothing left has no Book: {full_html}"
    );
    assert_eq!(full_html.matches("Sold out").count(), 2, "{full_html}");

    let freed_html = section(&freed);
    assert!(
        freed_html.contains("Book") && !freed_html.contains("Sold out"),
        "{freed_html}"
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_words_are_translated_into_malay_and_chinese(app: Application) -> laravel::Result<()> {
    quiet_demo(&app).await?;
    let tour = tour().await?;
    let (package, prices) = depart(&tour, civil::date(2027, 2, 4), &[("Adult", 5), ("Child", 1)]).await?;
    book(&package, &prices[1], 1, false).await?;

    for (locale, book_word, sold_out) in [
        ("ms", "Tempah", "Habis dijual"),
        ("zh", "预订", "已售罄"),
        ("en", "Book", "Sold out"),
    ] {
        let switched = app.get(format!("/locale/{locale}")).await;
        let html = app
            .get("/tours/penang-getaway")
            .with_cookies_from(&switched)
            .await
            .text();
        assert!(html.contains(&format!(">{book_word}<")), "{locale}: no {book_word}");
        assert!(html.contains(sold_out), "{locale}: no {sold_out}");
    }

    Ok(())
}

async fn queries_of(app: &Application, path: &str) -> usize {
    let seen = Arc::new(Mutex::new(0usize));
    let sink = Arc::clone(&seen);
    let on = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let flag = Arc::clone(&on);
    db::listen(move |_| {
        if flag.load(std::sync::atomic::Ordering::SeqCst) {
            *sink.lock().unwrap() += 1;
        }
    });
    app.get(path).await.assert_ok();
    on.store(false, std::sync::atomic::Ordering::SeqCst);

    *seen.lock().unwrap()
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_tour_page_runs_the_same_queries_for_one_departure_and_for_six_with_bookings(
    app: Application,
) -> laravel::Result<()> {
    quiet_demo(&app).await?;
    let tour = tour().await?;
    let mut counts = Vec::new();

    for departures in [1, 6] {
        for table in ["booking_guests", "bookings", "package_prices", "packages"] {
            db::table(table).delete().await?;
        }
        for n in 0..departures {
            let (package, prices) = depart(&tour, civil::date(2027, 2, 1 + n), &[("Adult", 3), ("Child", 2)]).await?;
            book(&package, &prices[0], 2, false).await?;
            book(&package, &prices[1], 1, false).await?;
        }
        counts.push(queries_of(&app, "/tours/penang-getaway").await);
    }

    assert_eq!(counts[0], counts[1], "a query for each departure");

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_guest_who_presses_book_signs_in_and_lands_on_the_form_with_that_departure_chosen(
    app: Application,
) -> laravel::Result<()> {
    quiet_demo(&app).await?;
    let tour = tour().await?;
    let (package, _) = depart(&tour, civil::date(2027, 2, 4), &[("Adult", 5)]).await?;
    app::models::User::factory()
        .role(app::models::Role::Customer)
        .create()
        .await?;

    let denied = app.get(book_link(&package)).await;
    denied.assert_redirect_to("/admin/login");
    let signed_in = app.post("/demo/sign-in/customer").with_cookies_from(&denied).await;
    let landed = signed_in.header("location").unwrap_or_default().to_string();
    assert!(
        landed.contains("/admin/bookings/create") && landed.contains(&package.id.to_string()),
        "the guest lands on {landed}"
    );

    let form = app.get(&landed).with_cookies_from(&signed_in).await;
    form.assert_ok();
    assert!(
        form.text().contains("\"package_id\":\"") || form.text().contains("optionLabels"),
        "the form opens"
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn signing_in_without_a_page_to_return_to_goes_to_the_panel(app: Application) -> laravel::Result<()> {
    quiet_demo(&app).await?;
    app::models::User::factory()
        .role(app::models::Role::Customer)
        .create()
        .await?;

    app.post("/demo/sign-in/customer").await.assert_redirect_to("/admin");

    Ok(())
}

#[test]
fn only_a_page_of_the_panel_is_returned_to() {
    use app::demo::sign_in::panel_path;

    assert_eq!(
        panel_path("http://localhost/admin/bookings/create?fill[package_id]=3").as_deref(),
        Some("/admin/bookings/create?fill[package_id]=3")
    );
    assert_eq!(
        panel_path("https://demo.example.com/admin/tours").as_deref(),
        Some("/admin/tours")
    );
    assert_eq!(panel_path("/admin/bookings").as_deref(), Some("/admin/bookings"));
    for foreign in [
        "https://evil.example/",
        "https://evil.example/elsewhere",
        "//evil.example/admin",
        "/\\evil.example/admin",
        "http://localhost/not-the-panel",
        "http://localhost/administrator",
        "javascript:alert(1)",
        "",
        "http://localhost/admin/../etc",
        "http://localhost/admin\nSet-Cookie: x=1",
    ] {
        assert_eq!(panel_path(foreign), None, "{foreign:?}");
    }
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn without_the_demo_the_tour_page_has_no_departures_and_no_book(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    let tour = tour().await?;
    let (package, _) = depart(&tour, civil::date(2031, 2, 4), &[("Adult", 5)]).await?;

    let html = app.get("/tours/penang-getaway").await.text();

    assert!(!html.contains(">Book<") && !html.contains("Sold out"), "{html}");
    assert!(!html.contains(&format!("fill[package_id]={}", package.id)));

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_sign_in_buttons_ask_in_json_and_are_told_where_to_go(app: Application) -> laravel::Result<()> {
    quiet_demo(&app).await?;
    let tour = tour().await?;
    let (package, _) = depart(&tour, civil::date(2027, 2, 4), &[("Adult", 5)]).await?;
    app::models::User::factory()
        .role(app::models::Role::Customer)
        .create()
        .await?;

    // Straight from the login page: the panel.
    let plain = app
        .post("/demo/sign-in/customer")
        .header("accept", "application/json")
        .await;
    plain.assert_ok();
    assert_eq!(plain.json()["redirect"], "/admin");

    // From the page of a departure: the booking form with it chosen.
    let denied = app.get(book_link(&package)).await;
    let told = app
        .post("/demo/sign-in/customer")
        .header("accept", "application/json")
        .with_cookies_from(&denied)
        .await;
    told.assert_ok();
    let redirect = told.json()["redirect"].as_str().unwrap().to_string();
    assert!(
        redirect.starts_with("/admin/bookings/create") && redirect.contains(&package.id.to_string()),
        "{redirect}"
    );

    // The button's script goes where it is told, and only inside the panel.
    let script = std::fs::read_to_string("public/halogen/components/demo-sign-in.js").unwrap();
    assert!(script.contains("redirect"), "the script ignores the answer");
    assert!(
        !script.contains("assign('/admin')"),
        "the script always goes to the panel"
    );

    Ok(())
}
