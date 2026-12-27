//! The packages and flights lists: what they show, how they search and filter, and what their view pages say.

use app::admin::resources::{FlightResource, PackageResource};
use app::models::{Airline, Airport, Flight, Package, PackageFlight, PackagePrice, Role, Tour, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::civil;
use serde_json::{Map, Value};

type Props = Map<String, Value>;

fn named<'a>(items: &'a Value, name: &str) -> &'a Value {
    items
        .as_array()
        .and_then(|items| items.iter().find(|item| item["name"] == name))
        .unwrap_or_else(|| panic!("no `{name}` in {items}"))
}

fn listed(props: &Props) -> Vec<u64> {
    props["records"]["data"]
        .as_array()
        .expect("the records")
        .iter()
        .filter_map(|record| record["id"].as_u64())
        .collect()
}

async fn manager() -> laravel::Result<User> {
    User::factory().role(Role::Manager).create().await
}

async fn departure(tour: &Tour, day: civil::Date) -> laravel::Result<Package> {
    let package = create!(Package::factory() { tour, departs_on: day }).await?;
    create!(PackagePrice::factory() { package: &package, price_sen: 218_000, seats: 10 }).await?;

    Ok(package)
}

async fn airport(iata: &str) -> laravel::Result<Airport> {
    Ok(Airport::query().filter(Airport::iata.eq(iata)).first().await?.unwrap())
}

async fn airline(iata: &str) -> laravel::Result<Airline> {
    Ok(Airline::query().filter(Airline::iata.eq(iata)).first().await?.unwrap())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_list_shows_the_tour_date_price_range_and_seats_of_active_prices_soonest_first(
    app: Application,
) -> laravel::Result<()> {
    let manager = manager().await?;
    let tour = create!(Tour::factory() { name: "Penang Getaway" }).await?;
    let later = departure(&tour, civil::date(2031, 3, 1)).await?;
    let sooner = departure(&tour, civil::date(2031, 2, 1)).await?;
    create!(PackagePrice::factory() { package: &sooner, price_sen: 246_050, seats: 5 }).await?;
    create!(PackagePrice::factory().inactive() { package: &sooner, price_sen: 99_900, seats: 100 }).await?;
    create!(PackagePrice::factory().deleted() { package: &sooner, price_sen: 1, seats: 1000 }).await?;

    let page = app
        .halogen()
        .index::<PackageResource>()
        .acting_as(&manager)
        .await
        .assert_halogen();

    assert_eq!(listed(&page.page().props), [sooner.id, later.id]);
    let shown = serde_json::to_string(&page.page().props).unwrap();
    for text in ["Penang Getaway", "RM 2,180 to RM 2,460.50", "2031-02-01"] {
        assert!(shown.contains(text), "the list lacks {text}: {shown}");
    }
    assert!(
        !shown.contains("RM 999"),
        "an inactive price is not in the range: {shown}"
    );
    let seats = serde_json::to_string(&page.page().props["records"]["data"][0]).unwrap();
    assert!(seats.contains("\"seats\":15"), "10 and 5 seats make 15: {seats}");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_list_searches_by_tour_and_filters_by_tour_active_departure_dates_and_deleted(
    app: Application,
) -> laravel::Result<()> {
    let manager = manager().await?;
    let penang = create!(Tour::factory() { name: "Penang Getaway" }).await?;
    let hanoi = create!(Tour::factory() { name: "Hanoi Weekend" }).await?;
    let a = departure(&penang, civil::date(2031, 2, 1)).await?;
    let b = departure(&hanoi, civil::date(2031, 3, 10)).await?;
    let c = create!(Package::factory().inactive() { tour: &penang, departs_on: civil::date(2031, 4, 1) }).await?;
    let gone = create!(Package::factory().deleted() { tour: &hanoi, departs_on: civil::date(2031, 5, 1) }).await?;

    let page = app
        .halogen()
        .index::<PackageResource>()
        .acting_as(&manager)
        .await
        .assert_halogen();
    let filters = &page.page().props["resource"]["table"]["filters"];
    for name in ["tour", "is_active", "departs_on", "trashed"] {
        named(filters, name);
    }

    for (request, expected) in [
        (app.halogen(), vec![a.id, b.id, c.id]),
        (app.halogen().search("Penang"), vec![a.id, c.id]),
        (app.halogen().search("hanoi"), vec![b.id]),
        (app.halogen().search("Nowhere"), vec![]),
        (app.halogen().filter_named("tour", hanoi.id.to_string()), vec![b.id]),
        (app.halogen().filter_named("is_active", "false"), vec![c.id]),
        (
            app.halogen().filter_named("departs_on", "2031-03-01..2031-04-30"),
            vec![b.id, c.id],
        ),
        (app.halogen().filter_named("departs_on", "2031-03-15.."), vec![c.id]),
        (app.halogen().filter_named("trashed", "0"), vec![gone.id]),
        (
            app.halogen().filter_named("trashed", "1"),
            vec![a.id, b.id, c.id, gone.id],
        ),
    ] {
        let page = request
            .index::<PackageResource>()
            .acting_as(&manager)
            .await
            .assert_halogen();
        let mut ids = listed(&page.page().props);
        ids.sort();
        assert_eq!(ids, expected);
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_view_page_of_a_package_lists_its_prices_and_its_flights_in_order(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let tour = create!(Tour::factory() { name: "Hanoi Weekend", days: 4 }).await?;
    let package = departure(&tour, civil::date(2031, 2, 4)).await?;
    create!(PackagePrice::factory().inactive() { package: &package, name: "Child", price_sen: 150_000 }).await?;
    let out = create!(Flight::factory() {
        airline: airline("MH").await?,
        number: "MH 9851",
        departure_airport: airport("KUL").await?,
        arrival_airport: airport("HAN").await?,
        departs_at: civil::date(2031, 2, 4).at(9, 40, 0, 0),
        arrives_at: civil::date(2031, 2, 4).at(12, 5, 0, 0),
    })
    .await?;
    let back = create!(Flight::factory() {
        airline: airline("MH").await?,
        number: "MH 9852",
        departure_airport: airport("HAN").await?,
        arrival_airport: airport("KUL").await?,
        departs_at: civil::date(2031, 2, 7).at(14, 0, 0, 0),
        arrives_at: civil::date(2031, 2, 7).at(18, 0, 0, 0),
    })
    .await?;
    create!(PackageFlight::factory() { package: &package, flight: &back, position: 2 }).await?;
    create!(PackageFlight::factory() { package: &package, flight: &out, position: 1 }).await?;

    let shown = app
        .halogen()
        .show::<PackageResource>(package.id)
        .acting_as(&manager)
        .await
        .assert_halogen();
    let shown = serde_json::to_string(&shown.page().props).unwrap();

    for text in [
        "Hanoi Weekend",
        "2031-02-04",
        "Feb 7, 2031",
        "Adult twin share",
        "RM 2,180",
        "Child",
        "RM 1,500",
    ] {
        assert!(shown.contains(text), "the view page lacks {text}: {shown}");
    }
    let first = shown.find("MH 9851, Kuala Lumpur 09:40 to Hanoi 12:05").expect(&shown);
    let second = shown.find("MH 9852, Hanoi 14:00 to Kuala Lumpur 18:00").expect(&shown);
    assert!(first < second);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_flights_list_searches_and_filters_by_airline_airports_dates_and_deleted(
    app: Application,
) -> laravel::Result<()> {
    let manager = manager().await?;
    let flight = |number: &'static str, airline_iata: &'static str, from: &'static str, to: &'static str, day: u8| async move {
        create!(Flight::factory() {
            number,
            airline: airline(airline_iata).await?,
            departure_airport: airport(from).await?,
            arrival_airport: airport(to).await?,
            departs_at: civil::date(2031, 2, day as i8).at(9, 0, 0, 0),
            arrives_at: civil::date(2031, 2, day as i8).at(15, 0, 0, 0),
        })
        .await
    };
    let a = flight("MH 9001", "MH", "KUL", "HAN", 4).await?;
    let b = flight("QR 9002", "QR", "KUL", "DOH", 10).await?;
    let c = flight("MH 9003", "MH", "HAN", "KUL", 20).await?;
    let gone = create!(Flight::factory().deleted() { number: "MH 9004", airline: airline("MH").await?,
        departure_airport: airport("KUL").await?, arrival_airport: airport("DOH").await?,
        departs_at: civil::date(2031, 2, 5).at(9, 0, 0, 0), arrives_at: civil::date(2031, 2, 5).at(15, 0, 0, 0) })
    .await?;

    let page = app
        .halogen()
        .index::<FlightResource>()
        .acting_as(&manager)
        .await
        .assert_halogen();
    let filters = &page.page().props["resource"]["table"]["filters"];
    for name in [
        "airline_id",
        "departure_airport_id",
        "arrival_airport_id",
        "departs_at",
        "trashed",
    ] {
        named(filters, name);
    }

    let (mh, qr) = (airline("MH").await?.id, airline("QR").await?.id);
    let (kul, han) = (airport("KUL").await?.id, airport("HAN").await?.id);
    for (request, expected) in [
        (app.halogen(), vec![a.id, b.id, c.id]),
        (app.halogen().search("QR 9002"), vec![b.id]),
        (
            app.halogen().filter_named("airline_id", mh.to_string()),
            vec![a.id, c.id],
        ),
        (app.halogen().filter_named("airline_id", qr.to_string()), vec![b.id]),
        (
            app.halogen().filter_named("departure_airport_id", kul.to_string()),
            vec![a.id, b.id],
        ),
        (
            app.halogen().filter_named("arrival_airport_id", han.to_string()),
            vec![a.id],
        ),
        (
            app.halogen().filter_named("departs_at", "2031-02-08..2031-02-28"),
            vec![b.id, c.id],
        ),
        (app.halogen().filter_named("trashed", "0"), vec![gone.id]),
    ] {
        let page = request
            .index::<FlightResource>()
            .acting_as(&manager)
            .await
            .assert_halogen();
        let mut ids = listed(&page.page().props);
        ids.sort();
        assert_eq!(ids, expected);
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_flights_list_shows_the_soonest_departure_first_with_its_landing_and_type(
    app: Application,
) -> laravel::Result<()> {
    let manager = manager().await?;
    let flight = |day: i8| async move {
        create!(Flight::factory() {
            airline: airline("MH").await?,
            departure_airport: airport("KUL").await?,
            arrival_airport: airport("HAN").await?,
            departs_at: civil::date(2031, 2, day).at(9, 0, 0, 0),
            arrives_at: civil::date(2031, 2, day).at(12, 30, 0, 0),
        })
        .await
    };
    let (late, early, middle) = (flight(20).await?, flight(2).await?, flight(11).await?);

    let page = app
        .halogen()
        .index::<FlightResource>()
        .acting_as(&manager)
        .await
        .assert_halogen();

    let ids: Vec<u64> = page.page().props["records"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|record| record["id"].as_u64())
        .collect();
    assert_eq!(ids, [early.id, middle.id, late.id]);
    let columns = serde_json::to_string(&page.page().props["resource"]["table"]["columns"]).unwrap();
    for name in ["arrives_at", "type"] {
        assert!(
            columns.contains(&format!("\"name\":\"{name}\"")),
            "no {name} column: {columns}"
        );
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_view_page_writes_the_return_day_like_the_departure_day(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let tour = create!(Tour::factory() { days: 4 }).await?;
    let package = departure(&tour, civil::date(2031, 2, 4)).await?;

    let page = app
        .halogen()
        .show::<PackageResource>(package.id)
        .acting_as(&manager)
        .await
        .assert_halogen();
    let page = serde_json::to_string(&page.page().props).unwrap();

    assert!(page.contains("Feb 7, 2031"), "{page}");
    assert!(
        !page.contains("2031-02-07"),
        "the date reads as the departure day does on the page"
    );

    Ok(())
}
