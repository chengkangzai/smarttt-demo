//! The flight form: times are the local wall times of a ticket, and a flight must land after it takes off, compared
//! as real moments in each airport's time zone.

use app::admin::resources::FlightResource;
use app::models::{Airline, Airport, Flight, Role, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::civil;
use serde_json::{Value, json};

async fn airport(iata: &str) -> laravel::Result<Airport> {
    Ok(Airport::query().filter(Airport::iata.eq(iata)).first().await?.unwrap())
}

async fn airline(iata: &str) -> laravel::Result<Airline> {
    Ok(Airline::query().filter(Airline::iata.eq(iata)).first().await?.unwrap())
}

/// The flight form as the browser sends it.
async fn form(from: &str, to: &str, departs_at: &str, arrives_at: &str) -> laravel::Result<Value> {
    Ok(json!({
        "airline_id": airline("MH").await?.id,
        "number": "MH 9001",
        "departure_airport_id": airport(from).await?.id,
        "arrival_airport_id": airport(to).await?.id,
        "departs_at": departs_at,
        "arrives_at": arrives_at,
        "class": "economy",
        "type": "outbound",
        "price_sen": "320.50",
    }))
}

async fn manager() -> laravel::Result<User> {
    User::factory().role(Role::Manager).create().await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_night_flight_west_is_saved_with_the_times_on_the_ticket(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;

    app.halogen()
        .store_raw::<FlightResource>(form("KUL", "CDG", "2027-01-14T23:55", "2027-01-15T06:30").await?)
        .acting_as(&manager)
        .await
        .assert_redirect_contains("/edit");

    let flight = Flight::query().first().await?.unwrap();
    assert_eq!(flight.departs_at, civil::date(2027, 1, 14).at(23, 55, 0, 0));
    assert_eq!(flight.arrives_at, civil::date(2027, 1, 15).at(6, 30, 0, 0));
    assert_eq!(flight.price_sen, 32_050, "an admin types ringgit, the column holds sen");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_short_flight_west_may_land_at_the_clock_time_it_left(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;

    // 10:00 in Kuala Lumpur and 10:00 in Jakarta are an hour apart, and the ticket says so.
    app.halogen()
        .store_raw::<FlightResource>(form("KUL", "CGK", "2027-03-01T10:00", "2027-03-01T10:00").await?)
        .acting_as(&manager)
        .await
        .assert_redirect_contains("/edit");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_flight_that_lands_before_it_leaves_is_refused_with_a_reason(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;

    for (from, to, departs, arrives) in [
        // 08:30 in Jakarta is 01:30 UTC, before the 02:00 UTC take-off.
        ("KUL", "CGK", "2027-03-01T10:00", "2027-03-01T08:30"),
        // The same moment is no flight.
        ("KUL", "CGK", "2027-03-01T10:00", "2027-03-01T09:00"),
        // Plainly the day before.
        ("KUL", "CDG", "2027-01-14T23:55", "2027-01-14T06:30"),
    ] {
        let response = app
            .halogen()
            .store_raw::<FlightResource>(form(from, to, departs, arrives).await?)
            .acting_as(&manager)
            .await;
        response.assert_unprocessable();
        assert!(
            response.text().contains("must land after it takes off"),
            "{departs} to {arrives}: {}",
            response.text()
        );
    }
    assert_eq!(Flight::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn an_edit_is_checked_the_same_way(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let flight = create!(Flight::factory() {
        airline: airline("MH").await?,
        departure_airport: airport("KUL").await?,
        arrival_airport: airport("CDG").await?,
        departs_at: civil::date(2027, 1, 14).at(23, 55, 0, 0),
        arrives_at: civil::date(2027, 1, 15).at(6, 30, 0, 0),
    })
    .await?;

    app.halogen()
        .update_raw::<FlightResource>(
            flight.id,
            form("KUL", "CDG", "2027-01-14T23:55", "2027-01-14T16:00").await?,
        )
        .acting_as(&manager)
        .await
        .assert_unprocessable();
    assert_eq!(
        Flight::find_or_fail(flight.id).await?.arrives_at,
        civil::date(2027, 1, 15).at(6, 30, 0, 0)
    );

    // Landing in Singapore instead: 03:30 there is 19:30 UTC, after the 15:55 UTC take-off.
    app.halogen()
        .update_raw::<FlightResource>(
            flight.id,
            form("KUL", "SIN", "2027-01-14T23:55", "2027-01-15T03:30").await?,
        )
        .acting_as(&manager)
        .await
        .assert_redirect_contains("/edit");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_flight_needs_known_airports_and_a_price_that_is_one(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let save = |changes: Value| {
        let (app, manager) = (&app, &manager);
        async move {
            let mut body = form("KUL", "CDG", "2027-01-14T23:55", "2027-01-15T06:30").await?;
            body.as_object_mut()
                .unwrap()
                .extend(changes.as_object().unwrap().clone());
            Ok::<_, laravel::Error>(app.halogen().store_raw::<FlightResource>(body).acting_as(manager).await)
        }
    };

    for changes in [
        json!({"departure_airport_id": 999_999}),
        json!({"arrival_airport_id": 999_999}),
        json!({"airline_id": 999_999}),
        json!({"price_sen": "-1"}),
        json!({"price_sen": "10.999"}),
        json!({"class": "steerage"}),
        json!({"type": "sideways"}),
        json!({"number": ""}),
    ] {
        save(changes.clone()).await?.assert_unprocessable();
    }
    assert_eq!(Flight::query().count().await?, 0);

    for class in ["economy", "premium_economy", "business", "first"] {
        save(json!({"class": class})).await?.assert_redirect_contains("/edit");
    }

    Ok(())
}
