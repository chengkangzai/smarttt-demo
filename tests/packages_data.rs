//! The tables of SPEC.md, "Packages and flights": their short fixed lists, their models, factories and relations.

use app::models::{Airline, Airport, Flight, FlightClass, FlightType, Package, PackageFlight, PackagePrice, Tour};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::civil;

#[laravel::test]
async fn the_tables_exist_on_ashween_and_hold_only_the_two_short_lists(_app: Application) -> laravel::Result<()> {
    assert_eq!(Package::query().count().await?, 0);
    assert_eq!(PackagePrice::query().count().await?, 0);
    assert_eq!(Flight::query().count().await?, 0);
    assert_eq!(PackageFlight::query().count().await?, 0);
    assert!(Airline::query().count().await? >= 12);
    assert!(Airport::query().count().await? >= 20);

    Ok(())
}

#[laravel::test]
async fn the_lists_hold_the_airlines_and_airports_of_the_sample_routes(_app: Application) -> laravel::Result<()> {
    for iata in ["MH", "AK", "OD", "SQ", "QR", "TK", "VN", "CI", "BR", "EK"] {
        let airline = Airline::query().filter(Airline::iata.eq(iata)).first().await?;
        assert!(airline.is_some(), "no airline {iata}");
    }
    let zone = |iata: &'static str| async move {
        Airport::query()
            .filter(Airport::iata.eq(iata))
            .first()
            .await
            .map(|airport| airport.map(|airport| airport.time_zone))
    };
    assert_eq!(zone("KUL").await?.as_deref(), Some("Asia/Kuala_Lumpur"));
    assert_eq!(zone("CDG").await?.as_deref(), Some("Europe/Paris"));
    assert_eq!(zone("DPS").await?.as_deref(), Some("Asia/Makassar"));
    for iata in ["HAN", "TPE", "VCE", "AMS", "DOH", "IST"] {
        assert!(zone(iata).await?.is_some(), "no airport {iata}");
    }

    Ok(())
}

#[laravel::test]
async fn every_airport_time_zone_is_one_the_clock_knows(_app: Application) -> laravel::Result<()> {
    for airport in Airport::query().get().await? {
        assert!(
            civil::date(2027, 1, 1).in_tz(&airport.time_zone).is_ok(),
            "{} has the time zone {}",
            airport.iata,
            airport.time_zone
        );
    }
    let iatas = Airport::query().pluck(Airport::iata).await?;
    let unique: std::collections::HashSet<_> = iatas.iter().collect();
    assert_eq!(unique.len(), iatas.len(), "an airport appears twice");

    Ok(())
}

#[laravel::test]
async fn a_package_has_a_tour_prices_and_flights_in_order(_app: Application) -> laravel::Result<()> {
    let tour = create!(Tour::factory() { days: 5, nights: 4 }).await?;
    let package = create!(Package::factory() { tour: &tour, departs_on: civil::date(2027, 2, 4) }).await?;
    let adult =
        create!(PackagePrice::factory() { package: &package, name: "Adult", price_sen: 218_000, seats: 12 }).await?;
    create!(PackagePrice::factory().inactive() { package: &package, name: "Child" }).await?;
    let out = create!(Flight::factory() { r#type: FlightType::Outbound }).await?;
    let back = create!(Flight::factory() { r#type: FlightType::Return, class: FlightClass::Business }).await?;
    // Saved in the opposite order of their position, to show that position decides.
    create!(PackageFlight::factory() { package: &package, flight: &back, position: 2 }).await?;
    create!(PackageFlight::factory() { package: &package, flight: &out, position: 1 }).await?;

    let package = Package::query()
        .with((Package::tour, Package::prices))
        .find_or_fail(package.id)
        .await?;
    assert_eq!(package.tour.id, tour.id);
    assert_eq!(package.prices.len(), 2);
    assert_eq!(
        package
            .prices
            .iter()
            .find(|price| price.id == adult.id)
            .unwrap()
            .price_sen,
        218_000
    );
    assert!(package.is_active);
    assert_eq!(package.returns_on(&tour), civil::date(2027, 2, 8));

    let flights: Vec<_> = package
        .ordered_flights()
        .with(PackageFlight::flight)
        .get()
        .await?
        .into_iter()
        .map(|link| (link.flight.id, link.flight.class))
        .collect();
    assert_eq!(
        flights,
        [(out.id, FlightClass::Economy), (back.id, FlightClass::Business)]
    );

    Ok(())
}

#[laravel::test]
async fn one_flight_serves_several_packages(_app: Application) -> laravel::Result<()> {
    let flight = Flight::factory().create().await?;
    let (first, second) = (Package::factory().create().await?, Package::factory().create().await?);
    for package in [&first, &second] {
        create!(PackageFlight::factory() { package, flight: &flight, position: 1 }).await?;
    }

    assert_eq!(
        PackageFlight::query()
            .filter(PackageFlight::flight_id.eq(flight.id))
            .count()
            .await?,
        2
    );

    Ok(())
}

#[laravel::test]
async fn packages_prices_and_flights_go_to_the_trash_and_a_tour_with_packages_stays(
    _app: Application,
) -> laravel::Result<()> {
    let package = Package::factory().deleted().create().await?;
    let price = PackagePrice::factory().deleted().create().await?;
    let flight = Flight::factory().deleted().create().await?;
    assert!(package.deleted_at.is_some() && price.deleted_at.is_some() && flight.deleted_at.is_some());

    let tour = Tour::find_or_fail(package.tour_id).await?;
    let removed = laravel::db::table("tours")
        .filter(laravel::db::col("id").eq(tour.id))
        .delete()
        .await;
    assert!(removed.is_err(), "the database keeps a tour that a package needs");

    Ok(())
}
