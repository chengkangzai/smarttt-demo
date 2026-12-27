//! The demo's public pages show dates and prices: the home board lists the next open departures, the search the next
//! departure of each tour, and a tour its open departures with prices and flights.

use std::sync::{Arc, Mutex};

use app::models::{Airport, Flight, Package, PackageFlight, PackagePrice, Tour};
use laravel::db;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, civil};

const BALI: &str = "bali-temples-and-rice-terraces";
const HANOI: &str = "ha-long-bay-and-hanoi";
const TAIPEI: &str = "taipei-city-and-hot-springs";

/// The first page view loads the sample content. The tests then put their own departures in its place, so what they
/// see doesn't depend on the sample departures. The clock stands at 20 January 2027 in Malaysia.
async fn empty_board(app: &Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.travel_to("2027-01-20T04:00:00Z".parse::<Timestamp>().unwrap());
    app.get("/").await.assert_ok();
    for table in [
        "payments",
        "booking_guests",
        "bookings",
        "flight_package",
        "package_prices",
        "packages",
        "flights",
    ] {
        db::table(table).delete().await?;
    }

    Ok(())
}

async fn tour(slug: &str) -> laravel::Result<Tour> {
    Ok(Tour::query().filter(Tour::slug.eq(slug)).first().await?.expect(slug))
}

/// A package of `tour` leaving on `day` with a price for each of `prices`, in sen.
async fn depart(tour: &Tour, day: civil::Date, prices: &[(&str, u32)]) -> laravel::Result<Package> {
    let package = create!(Package::factory() { tour, departs_on: day }).await?;
    for &(name, sen) in prices {
        create!(PackagePrice::factory() { package: &package, name, price_sen: sen }).await?;
    }

    Ok(package)
}

/// A flight between two airports of the list, with the times of the ticket.
async fn fly(
    number: &str,
    from: &str,
    to: &str,
    departs: civil::DateTime,
    arrives: civil::DateTime,
) -> laravel::Result<Flight> {
    let airport = |iata: String| async move {
        Airport::query()
            .filter(Airport::iata.eq(iata.as_str()))
            .first()
            .await
            .map(Option::unwrap)
    };
    create!(Flight::factory() {
        number,
        departure_airport: airport(from.to_string()).await?,
        arrival_airport: airport(to.to_string()).await?,
        departs_at: departs,
        arrives_at: arrives,
    })
    .await
}

async fn page(app: &Application, path: &str, locale: &str) -> laravel::testing::TestResponse {
    let switched = app.get(format!("/locale/{locale}")).await;

    app.get(path).with_cookies_from(&switched).await
}

// Home

#[laravel::test(app = app::testing::with_demo_mode)]
async fn home_lists_the_next_open_departures_soonest_first_one_for_each_tour(app: Application) -> laravel::Result<()> {
    empty_board(&app).await?;
    let (bali, hanoi, taipei) = (tour(BALI).await?, tour(HANOI).await?, tour(TAIPEI).await?);
    depart(&taipei, civil::date(2027, 2, 19), &[("Adult", 269_000)]).await?;
    depart(&bali, civil::date(2027, 2, 4), &[("Adult twin share", 218_000)]).await?;
    depart(&bali, civil::date(2027, 2, 5), &[("Adult", 100_000)]).await?;
    depart(
        &hanoi,
        civil::date(2027, 2, 11),
        &[("Adult", 246_000), ("Child", 200_000)],
    )
    .await?;

    let response = app.get("/").await;
    response.assert_ok();

    assert_eq!(response.text().matches("data-board-row").count(), 3);
    response
        .assert_see_text("Next departures from Kuala Lumpur")
        .assert_dont_see_text("Where to next from Kuala Lumpur?")
        .assert_see_text_in_order(&[
            "4 Feb",
            "Bali Temples and Rice Terraces",
            "5 days",
            "RM 2,180",
            "11 Feb",
            "Ha Long Bay and Hanoi",
            "4 days",
            "from RM 2,000",
            "19 Feb",
            "Taipei City and Hot Springs",
            "5 days",
            "RM 2,690",
        ])
        .assert_dont_see_text("RM 1,000")
        .assert_dont_see_text("from RM 2,180")
        .assert_see(&format!("href=\"/tours/{BALI}\""));

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn home_shows_six_rows_at_most(app: Application) -> laravel::Result<()> {
    empty_board(&app).await?;
    let tours = Tour::query().order_by(Tour::id).get().await?;
    for (n, tour) in tours.iter().enumerate() {
        depart(tour, civil::date(2027, 2, 1 + n as i8), &[("Adult", 100_000)]).await?;
    }
    depart(&tours[0], civil::date(2027, 2, 20), &[("Adult", 100_000)]).await?;

    let response = app.get("/").await;
    response.assert_ok();

    assert_eq!(response.text().matches("data-board-row").count(), 6);
    response
        .assert_see_text(&tours[5].name)
        .assert_dont_see_text(&tours[6].name);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_date_has_the_year_only_when_it_is_not_this_year(app: Application) -> laravel::Result<()> {
    empty_board(&app).await?;
    depart(&tour(BALI).await?, civil::date(2027, 12, 31), &[("Adult", 218_000)]).await?;
    depart(&tour(HANOI).await?, civil::date(2028, 1, 5), &[("Adult", 246_000)]).await?;

    let response = app.get("/").await;
    response.assert_ok();

    response.assert_see_text("31 Dec").assert_see_text("5 Jan 2028");
    assert!(!response.text().contains("31 Dec 2027"));

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn home_without_an_open_departure_shows_the_tours_without_dates_or_prices(
    app: Application,
) -> laravel::Result<()> {
    empty_board(&app).await?;
    let bali = tour(BALI).await?;
    // None of these is open: inactive, past, deleted, without an active price, and of a tour that is hidden.
    create!(Package::factory().inactive() { tour: &bali, departs_on: civil::date(2027, 3, 1) }).await?;
    depart(&bali, civil::date(2027, 1, 19), &[("Adult", 100_000)]).await?;
    let deleted = create!(Package::factory().deleted() { tour: &bali, departs_on: civil::date(2027, 3, 2) }).await?;
    create!(PackagePrice::factory() { package: &deleted }).await?;
    let hidden_price = create!(Package::factory() { tour: &bali, departs_on: civil::date(2027, 3, 3) }).await?;
    create!(PackagePrice::factory().inactive() { package: &hidden_price }).await?;
    let hanoi = tour(HANOI).await?;
    depart(&hanoi, civil::date(2027, 3, 4), &[("Adult", 100_000)]).await?;
    db::table("tours")
        .filter(db::col("id").eq(hanoi.id))
        .update(db::values! { is_active: false })
        .await?;

    let response = app.get("/").await;
    response.assert_ok();

    response
        .assert_see_text("Where to next from Kuala Lumpur?")
        .assert_dont_see_text("Next departures from Kuala Lumpur")
        .assert_see_text_in_order(&["Indonesia", "Bali Temples and Rice Terraces", "5 days"])
        .assert_dont_see("RM ");

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn home_speaks_malay_and_chinese(app: Application) -> laravel::Result<()> {
    empty_board(&app).await?;
    depart(
        &tour(BALI).await?,
        civil::date(2027, 3, 4),
        &[("Adult", 218_000), ("Child", 150_000)],
    )
    .await?;
    depart(&tour(HANOI).await?, civil::date(2028, 1, 5), &[("Adult", 246_000)]).await?;

    page(&app, "/", "ms")
        .await
        .assert_ok()
        .assert_see_text("Pelepasan seterusnya dari Kuala Lumpur")
        .assert_see_text_in_order(&["4 Mac", "5 hari", "dari RM 1,500", "5 Jan 2028", "RM 2,460"]);
    page(&app, "/", "zh")
        .await
        .assert_ok()
        .assert_see_text("从吉隆坡出发的下一批团期")
        .assert_see_text_in_order(&["3月4日", "5 天", "从 RM 1,500 起", "2028年1月5日", "RM 2,460"]);

    Ok(())
}

// Search

#[laravel::test(app = app::testing::with_demo_mode)]
async fn search_rows_carry_the_next_departure_and_the_lowest_price(app: Application) -> laravel::Result<()> {
    empty_board(&app).await?;
    depart(
        &tour(BALI).await?,
        civil::date(2027, 3, 4),
        &[("Adult", 218_000), ("Child", 150_000)],
    )
    .await?;
    depart(&tour(BALI).await?, civil::date(2027, 2, 4), &[("Adult", 230_000)]).await?;

    app.get("/tours/search?q=bali")
        .await
        .assert_ok()
        .assert_see_text_in_order(&["Bali Temples and Rice Terraces", "5 days", "4 Feb", "RM 2,300"])
        .assert_dont_see_text("4 Mar");
    app.get("/tours/search?q=hanoi")
        .await
        .assert_ok()
        .assert_see_text("Ha Long Bay and Hanoi")
        .assert_dont_see("RM ");

    Ok(())
}

// A tour

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_tour_lists_its_open_departures_with_dates_prices_and_flights(app: Application) -> laravel::Result<()> {
    empty_board(&app).await?;
    let hanoi = tour(HANOI).await?;
    let later = depart(&hanoi, civil::date(2027, 3, 4), &[("Adult twin share", 246_000)]).await?;
    let sooner = depart(
        &hanoi,
        civil::date(2027, 2, 4),
        &[("Adult twin share", 218_000), ("Child", 150_050), ("Senior", 200_000)],
    )
    .await?;
    create!(PackagePrice::factory().inactive() { package: &sooner, name: "Staff rate", price_sen: 99_900 }).await?;
    let out = fly(
        "MH 9851",
        "KUL",
        "HAN",
        civil::date(2027, 2, 4).at(9, 40, 0, 0),
        civil::date(2027, 2, 4).at(12, 5, 0, 0),
    )
    .await?;
    let back = fly(
        "MH 9852",
        "HAN",
        "KUL",
        civil::date(2027, 2, 7).at(14, 0, 0, 0),
        civil::date(2027, 2, 7).at(18, 0, 0, 0),
    )
    .await?;
    let gone = create!(Flight::factory().deleted() { number: "XX 1" }).await?;
    for (position, flight) in [(2, &back), (1, &out), (3, &gone)] {
        create!(PackageFlight::factory() { package: &sooner, flight, position }).await?;
    }
    // Past, inactive and deleted departures are not listed.
    depart(&hanoi, civil::date(2027, 1, 10), &[("Adult", 1_000)]).await?;
    create!(Package::factory().inactive() { tour: &hanoi, departs_on: civil::date(2027, 4, 1) }).await?;
    let _ = later;

    let response = app.get(format!("/tours/{HANOI}")).await;
    response.assert_ok();

    response
        .assert_see_text_in_order(&[
            "Departures",
            "4 Feb – 7 Feb",
            "Adult twin share",
            "RM 2,180",
            "Child",
            "RM 1,500.50",
            "Senior",
            "RM 2,000",
            "MH 9851, Kuala Lumpur 09:40 to Hanoi 12:05",
            "MH 9852, Hanoi 14:00 to Kuala Lumpur 18:00",
            "4 Mar – 7 Mar",
            "RM 2,460",
        ])
        .assert_dont_see_text("Staff rate")
        .assert_dont_see_text("RM 999")
        .assert_dont_see_text("XX 1")
        .assert_dont_see_text("RM 10")
        .assert_dont_see_text("1 Apr")
        .assert_dont_see_text("No departures are open");
    assert_eq!(response.text().matches("class=\"departure\"").count(), 2);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_tour_without_an_open_departure_says_so_and_points_to_the_enquiry(app: Application) -> laravel::Result<()> {
    empty_board(&app).await?;

    app.get(format!("/tours/{HANOI}"))
        .await
        .assert_ok()
        .assert_see_text("No departures are open for this tour right now. Use Ask about this tour and we will tell you when the next one is planned.")
        .assert_see_text("Ask about this tour")
        .assert_see("data-modal-open=\"enquiry\"");

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_tour_speaks_malay_and_chinese(app: Application) -> laravel::Result<()> {
    empty_board(&app).await?;
    let hanoi = tour(HANOI).await?;
    let package = depart(&hanoi, civil::date(2027, 3, 4), &[("Adult twin share", 218_000)]).await?;
    let out = fly(
        "MH 9851",
        "KUL",
        "HAN",
        civil::date(2027, 3, 4).at(9, 40, 0, 0),
        civil::date(2027, 3, 4).at(12, 5, 0, 0),
    )
    .await?;
    create!(PackageFlight::factory() { package: &package, flight: &out, position: 1 }).await?;

    page(&app, &format!("/tours/{HANOI}"), "ms")
        .await
        .assert_ok()
        .assert_see_text_in_order(&[
            "Pelepasan",
            "4 Mac – 7 Mac",
            "RM 2,180",
            "MH 9851, Kuala Lumpur 09:40 ke Hanoi 12:05",
        ]);
    page(&app, &format!("/tours/{HANOI}"), "zh")
        .await
        .assert_ok()
        .assert_see_text_in_order(&[
            "出发团期",
            "3月4日 – 3月7日",
            "RM 2,180",
            "MH 9851，Kuala Lumpur 09:40 至 Hanoi 12:05",
        ]);

    Ok(())
}

// How many queries a page runs

/// The queries that `path` runs, as their SQL.
async fn queries_of(app: &Application, path: &str) -> Vec<String> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let recording = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let on = Arc::clone(&recording);
    db::listen(move |query| {
        if on.load(std::sync::atomic::Ordering::SeqCst) {
            sink.lock().unwrap().push(query.sql.clone());
        }
    });
    app.get(path).await.assert_ok();
    recording.store(false, std::sync::atomic::Ordering::SeqCst);

    seen.lock().unwrap().clone()
}

/// Leaves `count` tours public, each with an open departure of two prices and two flights.
async fn tours_on_sale(count: usize) -> laravel::Result<()> {
    for table in [
        "payments",
        "booking_guests",
        "bookings",
        "flight_package",
        "package_prices",
        "packages",
        "flights",
    ] {
        db::table(table).delete().await?;
    }
    for (n, tour) in Tour::query().order_by(Tour::id).get().await?.into_iter().enumerate() {
        db::table("tours")
            .filter(db::col("id").eq(tour.id))
            .update(db::values! { is_active: n < count })
            .await?;
        if n < count {
            let package = depart(
                &tour,
                civil::date(2027, 2, 1 + n as i8),
                &[("Adult", 100_000), ("Child", 80_000)],
            )
            .await?;
            for position in 1..=2 {
                let flight = fly(
                    "MH 9001",
                    "KUL",
                    "HAN",
                    civil::date(2027, 2, 1).at(9, 0, 0, 0),
                    civil::date(2027, 2, 1).at(12, 0, 0, 0),
                )
                .await?;
                create!(PackageFlight::factory() { package: &package, flight: &flight, position }).await?;
            }
        }
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn no_page_runs_a_query_for_each_row(app: Application) -> laravel::Result<()> {
    empty_board(&app).await?;

    for path in ["/", "/tours/search"] {
        tours_on_sale(1).await?;
        let one = queries_of(&app, path).await;
        tours_on_sale(6).await?;
        let six = queries_of(&app, path).await;

        assert!(one.len() > 3, "{path} runs {} queries", one.len());
        assert_eq!(one.len(), six.len(), "{path}: {one:#?} against {six:#?}");
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_tour_page_runs_the_same_queries_for_one_departure_and_for_three(app: Application) -> laravel::Result<()> {
    empty_board(&app).await?;
    let hanoi = tour(HANOI).await?;
    let mut counts = Vec::new();
    for departures in [1, 3] {
        for table in [
            "payments",
            "booking_guests",
            "bookings",
            "flight_package",
            "package_prices",
            "packages",
            "flights",
        ] {
            db::table(table).delete().await?;
        }
        for n in 0..departures {
            let package = depart(
                &hanoi,
                civil::date(2027, 2, 1 + n),
                &[("Adult", 100_000), ("Child", 80_000)],
            )
            .await?;
            let flight = fly(
                "MH 9001",
                "KUL",
                "HAN",
                civil::date(2027, 2, 1).at(9, 0, 0, 0),
                civil::date(2027, 2, 1).at(12, 0, 0, 0),
            )
            .await?;
            create!(PackageFlight::factory() { package: &package, flight: &flight, position: 1 }).await?;
        }
        counts.push(queries_of(&app, &format!("/tours/{HANOI}")).await.len());
    }

    assert_eq!(counts[0], counts[1]);

    Ok(())
}

// Ashween and the agency-only site

async fn reads_no_departures(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    let admin = app::models::User::factory().admin().create().await?;
    let _ = admin;
    let tour = create!(Tour::factory() { name: "Penang Getaway", slug: "penang-getaway" }).await?;
    depart(&tour, civil::date(2031, 3, 1), &[("Adult", 218_000)]).await?;

    for path in ["/", "/tours/search", "/tours/penang-getaway"] {
        let queries = queries_of(&app, path).await;
        assert!(
            queries
                .iter()
                .all(|sql| !sql.contains("packages") && !sql.contains("flights") && !sql.contains("package_prices")),
            "{path} reads the departure tables: {queries:#?}"
        );
        app.get(path)
            .await
            .assert_ok()
            .assert_dont_see("RM ")
            .assert_dont_see_text("Departures");
    }

    Ok(())
}

#[laravel::test]
async fn ashween_pages_read_and_show_no_departures(app: Application) -> laravel::Result<()> {
    reads_no_departures(app).await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_agency_site_without_the_demo_keeps_the_public_pages_as_they_were(app: Application) -> laravel::Result<()> {
    reads_no_departures(app).await
}
