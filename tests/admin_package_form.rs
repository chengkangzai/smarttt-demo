//! The package form: prices and flights are edited inside the package, money is typed as an admin writes it, and a
//! new package can't leave in the past.

use app::admin::resources::PackageResource;
use app::models::{Flight, Package, PackageFlight, PackagePrice, Role, Tour, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, civil};
use serde_json::{Value, json};

/// The package form as the browser sends it.
fn form(tour: &Tour, departs_on: &str, prices: Value, flights: Value) -> Value {
    json!({
        "tour_id": tour.id,
        "departs_on": departs_on,
        "is_active": true,
        "live_prices": prices,
        "package_flights": flights,
    })
}

fn adult(price: Value) -> Value {
    json!({"name": "Adult twin share", "price_sen": price, "seats": 12, "is_active": true})
}

async fn manager() -> laravel::Result<User> {
    User::factory().role(Role::Manager).create().await
}

async fn prices_of(package: &Package) -> laravel::Result<Vec<PackagePrice>> {
    package
        .prices()
        .filter(PackagePrice::deleted_at.is_null())
        .order_by(PackagePrice::id)
        .get()
        .await
}

fn at(utc: &str) -> Timestamp {
    utc.parse().unwrap()
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_manager_creates_a_package_with_prices_and_flights_in_order(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let tour = Tour::factory().create().await?;
    let (out, back) = (Flight::factory().create().await?, Flight::factory().create().await?);
    let flights = json!([{"flight_id": out.id}, {"flight_id": back.id}]);
    let prices = json!([
        adult(json!("2,180.50")),
        {"name": "Child", "price_sen": 1999, "seats": 4, "is_active": false},
    ]);

    app.halogen()
        .store_raw::<PackageResource>(form(&tour, "2031-02-04", prices, flights))
        .acting_as(&manager)
        .await
        .assert_redirect_contains("/edit");

    let package = Package::query().first().await?.unwrap();
    assert_eq!(
        (package.tour_id, package.departs_on),
        (tour.id, civil::date(2031, 2, 4))
    );
    let prices = prices_of(&package).await?;
    assert_eq!(
        prices
            .iter()
            .map(|price| (price.name.as_str(), price.price_sen, price.seats, price.is_active))
            .collect::<Vec<_>>(),
        [
            ("Adult twin share", 218_050, 12, true),
            ("Child", 1_999 * 100, 4, false)
        ],
        "an admin types ringgit, the column holds sen"
    );
    let linked: Vec<_> = package
        .ordered_flights()
        .get()
        .await?
        .into_iter()
        .map(|link| (link.flight_id, link.position))
        .collect();
    assert_eq!(linked, [(out.id, 1), (back.id, 2)]);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn money_is_read_as_typed_and_refused_with_a_reason(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let tour = Tour::factory().create().await?;
    let save = |price: Value| {
        let (app, manager, body) = (
            &app,
            &manager,
            form(&tour, "2031-02-04", json!([adult(price)]), json!([])),
        );
        async move {
            app.halogen()
                .store_raw::<PackageResource>(body)
                .acting_as(manager)
                .await
        }
    };

    for (typed, sen) in [
        (json!("2180"), 218_000),
        (json!(2180), 218_000),
        (json!("2,180.5"), 218_050),
        (json!(0.05), 5),
    ] {
        save(typed.clone()).await.assert_redirect_contains("/edit");
        let package = Package::query().order_by(Package::id.desc()).first().await?.unwrap();
        assert_eq!(prices_of(&package).await?[0].price_sen, sen, "{typed}");
    }

    let before = Package::query().count().await?;
    for (typed, reason) in [
        (json!(-5), "can't be negative"),
        (json!("-5"), "can't be negative"),
        (json!(2180.505), "two decimals"),
        (json!("1.234"), "two decimals"),
        (json!(1_000_000.01), "more than RM 1,000,000"),
        (json!(99_999_999_999_i64), "more than RM 1,000,000"),
        (json!("abc"), "Enter an amount"),
        (json!("1,80"), "Enter an amount"),
    ] {
        let response = save(typed.clone()).await;
        response.assert_unprocessable();
        assert!(response.text().contains(reason), "{typed}: {}", response.text());
    }
    assert_eq!(Package::query().count().await?, before, "a refused price saves nothing");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_package_has_at_least_one_price(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let tour = Tour::factory().create().await?;

    app.halogen()
        .store_raw::<PackageResource>(form(&tour, "2031-02-04", json!([]), json!([])))
        .acting_as(&manager)
        .await
        .assert_unprocessable();

    let package = create!(Package::factory() { tour: &tour }).await?;
    let price = create!(PackagePrice::factory() { package: &package }).await?;
    app.halogen()
        .update_raw::<PackageResource>(package.id, form(&tour, "2031-02-04", json!([]), json!([])))
        .acting_as(&manager)
        .await
        .assert_unprocessable();
    assert!(PackagePrice::find(price.id).await?.is_some(), "the last price stays");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn an_unchanged_price_stays_the_same_row_and_a_removed_one_goes(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let tour = Tour::factory().create().await?;
    let package = create!(Package::factory() { tour: &tour, departs_on: civil::date(2031, 2, 4) }).await?;
    let adult_price =
        create!(PackagePrice::factory() { package: &package, name: "Adult", price_sen: 218_050, seats: 12 }).await?;
    let child =
        create!(PackagePrice::factory() { package: &package, name: "Child", price_sen: 150_000, seats: 4 }).await?;
    let senior =
        create!(PackagePrice::factory() { package: &package, name: "Senior", price_sen: 190_000, seats: 2 }).await?;

    // The edit page offers the stored amounts in ringgit, with sen only when there are any.
    let page = app
        .halogen()
        .edit::<PackageResource>(package.id)
        .acting_as(&manager)
        .await
        .assert_halogen()
        .resource::<PackageResource>();
    page.equals("record.live_prices.0.price_sen", 2180.5);
    page.equals("record.live_prices.1.price_sen", 1500);

    // Adult as it came, Child with a new price, Senior gone and a new row added.
    let prices = json!([
        {"id": adult_price.id, "name": "Adult", "price_sen": 2180.5, "seats": 12, "is_active": true},
        {"id": child.id, "name": "Child", "price_sen": "1400", "seats": 4, "is_active": true},
        {"name": "Infant", "price_sen": 300, "seats": 2, "is_active": true},
    ]);
    app.halogen()
        .update_raw::<PackageResource>(package.id, form(&tour, "2031-02-04", prices, json!([])))
        .acting_as(&manager)
        .await
        .assert_redirect_contains("/edit");

    let saved = prices_of(&package).await?;
    assert_eq!(saved.len(), 3);
    assert_eq!(
        (saved[0].id, saved[0].price_sen),
        (adult_price.id, 218_050),
        "an unchanged row is the same row"
    );
    assert_eq!(
        saved[0].updated_at, adult_price.updated_at,
        "and it is not written again"
    );
    assert_eq!((saved[1].id, saved[1].price_sen), (child.id, 140_000));
    assert_eq!(saved[2].name, "Infant");
    assert!(saved[2].id > senior.id);
    assert!(PackagePrice::find(senior.id).await?.is_none());

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn flights_are_reordered_removed_and_never_picked_twice(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let tour = Tour::factory().create().await?;
    let package = create!(Package::factory() { tour: &tour }).await?;
    create!(PackagePrice::factory() { package: &package }).await?;
    let (first, second, third) = (
        Flight::factory().create().await?,
        Flight::factory().create().await?,
        Flight::factory().create().await?,
    );
    let order = |package: &Package| {
        let package = package.clone();
        async move {
            let linked = package.ordered_flights().get().await?;
            Ok::<_, laravel::Error>(linked.into_iter().map(|link| link.flight_id).collect::<Vec<_>>())
        }
    };
    let price = json!([adult(json!(1000))]);
    let save = |flights: Value| {
        let (app, manager, body) = (&app, &manager, form(&tour, "2031-02-04", price.clone(), flights));
        let id = package.id;
        async move {
            app.halogen()
                .update_raw::<PackageResource>(id, body)
                .acting_as(manager)
                .await
        }
    };

    save(json!([{"flight_id": first.id}, {"flight_id": second.id}, {"flight_id": third.id}]))
        .await
        .assert_redirect_contains("/edit");
    assert_eq!(order(&package).await?, [first.id, second.id, third.id]);

    // Third and first, in that order: each keeps its own row, and the second goes.
    let links = package.ordered_flights().get().await?;
    let row = |flight: &Flight| links.iter().find(|link| link.flight_id == flight.id).unwrap().id;
    save(json!([
        {"id": row(&third), "flight_id": third.id},
        {"id": row(&first), "flight_id": first.id},
    ]))
    .await
    .assert_redirect_contains("/edit");
    assert_eq!(order(&package).await?, [third.id, first.id]);
    let kept = package.ordered_flights().get().await?;
    assert_eq!(
        (kept[0].id, kept[1].id),
        (row(&third), row(&first)),
        "a moved flight keeps its row"
    );

    // Taking a flight off and putting it back in one save is the same as keeping it.
    save(json!([{"flight_id": third.id}, {"flight_id": first.id}]))
        .await
        .assert_redirect_contains("/edit");
    assert_eq!(order(&package).await?, [third.id, first.id]);

    save(json!([{"flight_id": first.id}, {"flight_id": first.id}]))
        .await
        .assert_unprocessable();
    assert_eq!(
        order(&package).await?,
        [third.id, first.id],
        "a refused save changes nothing"
    );
    assert_eq!(PackageFlight::query().count().await?, 2);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_new_package_cannot_leave_in_the_past_but_an_old_one_can_be_edited(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let tour = Tour::factory().create().await?;
    let price = json!([adult(json!(1000))]);
    let create = |day: &str| {
        let (app, manager, body) = (&app, &manager, form(&tour, day, price.clone(), json!([])));
        async move {
            app.halogen()
                .store_raw::<PackageResource>(body)
                .acting_as(manager)
                .await
        }
    };

    // 00:30 on 10 January in Malaysia is still 9 January by the server's UTC clock.
    app.travel_to(at("2031-01-09T16:30:00Z"));
    create("2031-01-09").await.assert_unprocessable();
    assert_eq!(Package::query().count().await?, 0);
    create("2031-01-10").await.assert_redirect_contains("/edit");
    create("2031-02-01").await.assert_redirect_contains("/edit");

    let old = create!(Package::factory() { tour: &tour, departs_on: civil::date(2030, 6, 1) }).await?;
    create!(PackagePrice::factory() { package: &old }).await?;
    app.halogen()
        .update_raw::<PackageResource>(old.id, form(&tour, "2030-06-01", price.clone(), json!([])))
        .acting_as(&manager)
        .await
        .assert_redirect_contains("/edit");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_new_package_starts_with_three_price_rows_and_offers_the_usual_names(
    app: Application,
) -> laravel::Result<()> {
    let manager = manager().await?;

    let page = app.halogen().create::<PackageResource>().acting_as(&manager).await;

    assert!(page.text().contains("\"defaultItems\":3"));
    assert!(page.text().contains("Adult"));
    assert!(page.text().contains("Child"));
    assert!(page.text().contains("Senior"));

    Ok(())
}
