//! The demo's sample content has departures with prices and flights, stored as days from the reset, and `demo:reset`
//! puts them back with the rest, in one transaction.

use std::fs;
use std::path::{Path, PathBuf};

use app::models::{Flight, FlightType, Package, PackageFlight, PackagePrice, Tour};
use laravel::db;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan, civil};

fn at(utc: &str) -> Timestamp {
    utc.parse().unwrap()
}

async fn reset(app: &Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();

    Ok(())
}

async fn counts() -> laravel::Result<[u64; 4]> {
    Ok([
        Package::query().count().await?,
        PackagePrice::query().count().await?,
        Flight::query().count().await?,
        PackageFlight::query().count().await?,
    ])
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn every_tour_has_two_or_three_departures_with_prices_seats_and_flights_both_ways(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(at("2027-01-20T04:00:00Z"));
    reset(&app).await?;
    let today = Package::today();

    for tour in Tour::query().get().await? {
        let packages = Package::query()
            .filter(Package::tour_id.eq(tour.id))
            .order_by(Package::departs_on)
            .with((
                Package::live_prices,
                Package::package_flights
                    .query(|links| links.order_by(PackageFlight::position))
                    .with(PackageFlight::flight.with((Flight::departure_airport, Flight::arrival_airport))),
            ))
            .get()
            .await?;
        assert!(
            (2..=3).contains(&packages.len()),
            "{} has {}",
            tour.name,
            packages.len()
        );

        for package in packages {
            let what = format!("{} on {}", tour.name, package.departs_on);
            let days_out = (package.departs_on - today).get_days();
            assert!((7..=150).contains(&days_out), "{what} leaves in {days_out} days");
            assert!(package.is_active, "{what}");

            assert!(
                package.live_prices.len() >= 2,
                "{what} has {} prices",
                package.live_prices.len()
            );
            assert!(
                package.live_prices.iter().any(|price| price.name.starts_with("Adult")),
                "{what}"
            );
            for price in package.live_prices.iter() {
                assert!(price.is_active, "{what}");
                assert!(
                    (100_000..=1_500_000).contains(&price.price_sen),
                    "{what}: {}",
                    price.price_sen
                );
                assert!((1..=40).contains(&price.seats), "{what}");
            }

            let flights: Vec<&Flight> = package.package_flights.iter().map(|link| &*link.flight).collect();
            let types: Vec<FlightType> = flights.iter().map(|flight| flight.r#type).collect();
            assert!(
                types.contains(&FlightType::Outbound) && types.contains(&FlightType::Return),
                "{what}"
            );
            assert_eq!(
                flights[0].departs_at.date(),
                package.departs_on,
                "{what} flies out on its day"
            );
            assert_eq!(flights[0].departure_airport.iata, "KUL", "{what}");
            assert_eq!(flights.last().unwrap().arrival_airport.iata, "KUL", "{what} flies home");
            assert_eq!(
                flights
                    .iter()
                    .filter(|flight| flight.r#type == FlightType::Return)
                    .map(|f| f.departs_at.date())
                    .min(),
                Some(package.returns_on(&tour)),
                "{what} flies home on the day its tour ends"
            );
            for pair in flights.windows(2) {
                assert_eq!(
                    pair[0].arrival_airport.iata, pair[1].departure_airport.iata,
                    "{what} connects"
                );
            }
            for flight in &flights {
                assert!(
                    Flight::lands_after_takeoff(
                        flight.departs_at,
                        &flight.departure_airport.time_zone,
                        flight.arrives_at,
                        &flight.arrival_airport.time_zone
                    )?,
                    "{what}: {} lands before it leaves",
                    flight.number
                );
                let (code, number) = flight.number.split_once(' ').expect("a code and a number");
                assert_eq!(code.len(), 2, "{what}");
                assert!(
                    number.len() == 4 && number.starts_with('9'),
                    "{what}: {} is not plainly made up",
                    flight.number
                );
            }
        }
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_home_board_has_six_rows_on_the_day_of_the_reset_and_on_the_day_before_the_next(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(at("2027-01-20T04:00:00Z"));
    reset(&app).await?;

    for day in [0, 29] {
        app.travel_to(at("2027-01-20T04:00:00Z").checked_add((day * 24).hours()).unwrap());
        let response = app.get("/").await;
        response
            .assert_ok()
            .assert_see_text("Next departures from Kuala Lumpur");
        assert_eq!(response.text().matches("data-board-row").count(), 6, "day {day}");
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_departures_move_with_the_reset(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2027-01-20T04:00:00Z"));
    reset(&app).await?;
    let first: Vec<civil::Date> = Package::query()
        .order_by(Package::id)
        .pluck(Package::departs_on)
        .await?;

    app.travel_to(at("2027-03-01T04:00:00Z"));
    app.command("demo:reset").await.assert_successful();
    let second: Vec<civil::Date> = Package::query()
        .order_by(Package::id)
        .pluck(Package::departs_on)
        .await?;

    assert_eq!(first.len(), second.len());
    for (before, after) in first.iter().zip(&second) {
        assert_eq!((*after - *before).get_days(), 40, "20 January to 1 March");
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_reset_clears_what_visitors_added_in_an_order_the_keys_allow(app: Application) -> laravel::Result<()> {
    reset(&app).await?;
    let sample = counts().await?;
    assert!(
        sample[0] >= 20 && sample[1] > sample[0] && sample[2] > 0 && sample[3] > 0,
        "{sample:?}"
    );

    // A visitor adds a flight, a package with a price and that flight, and one more flight nobody uses.
    let flight = Flight::factory().create().await?;
    Flight::factory().create().await?;
    let package = create!(Package::factory() { tour: Tour::find_or_fail(1).await? }).await?;
    create!(PackagePrice::factory() { package: &package }).await?;
    create!(PackageFlight::factory() { package: &package, flight: &flight, position: 1 }).await?;
    assert_ne!(counts().await?, sample);

    app.command("demo:reset").await.assert_successful();

    assert_eq!(counts().await?, sample);

    Ok(())
}

/// A copy of the sample content in a scratch directory, so a test can break it.
fn copy_of_demo(name: &str) -> PathBuf {
    fn copy_dir(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_dir(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    let dir = std::env::temp_dir().join(format!("demo-departures-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    copy_dir(Path::new("database/demo"), &dir);

    dir
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_departure_that_cannot_load_leaves_the_old_content_whole(app: Application) -> laravel::Result<()> {
    reset(&app).await?;
    let flight = Flight::factory().create().await?;
    let before = counts().await?;
    let resets_before = db::table("demo_resets").count().await?;

    // The last flight names an airline that the list lacks: the import finds out after it has cleared the old rows.
    let dir = copy_of_demo("bad-airline");
    let json = fs::read_to_string(dir.join("content.json")).unwrap();
    let at = json.rfind("\"airline\": \"").expect("a flight with an airline") + "\"airline\": \"".len();
    fs::write(
        dir.join("content.json"),
        format!("{}ZZ{}", &json[..at], &json[at + 2..]),
    )
    .unwrap();

    app.command_args(["demo:reset", "--path", dir.to_str().unwrap()])
        .await
        .assert_failed();

    assert_eq!(counts().await?, before);
    assert!(
        Flight::find(flight.id).await?.is_some(),
        "the visitor's flight is still there"
    );
    assert_eq!(db::table("demo_resets").count().await?, resets_before);

    Ok(())
}
