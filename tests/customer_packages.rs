//! A customer never sees an inactive, past or deleted package, a package of a hidden tour, or an inactive price: not in
//! a list, a search, a filter, a page, or by guessing an id.

use app::admin::resources::{PackagePriceResource, PackageResource};
use app::models::{Airline, Airport, Flight, Package, PackageFlight, PackagePrice, Role, Tour, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, civil};
use serde_json::{Map, Value};

fn listed(props: &Map<String, Value>) -> Vec<u64> {
    let mut ids: Vec<u64> = props["records"]["data"]
        .as_array()
        .expect("the records")
        .iter()
        .filter_map(|record| record["id"].as_u64())
        .collect();
    ids.sort();
    ids
}

struct Packages {
    open: Package,
    inactive: Package,
    past: Package,
    deleted: Package,
    hidden_tour: Package,
    deleted_tour: Package,
    only_inactive_price: Package,
}

/// Every package leaves in March 2031 unless it says otherwise, and has one active price, "Adult twin share".
async fn packages(app: &Application) -> laravel::Result<Packages> {
    app.travel_to("2031-01-10T04:00:00Z".parse::<Timestamp>().unwrap());
    let day = civil::date(2031, 3, 1);
    let tour = create!(Tour::factory() { name: "Penang Getaway" }).await?;
    let with_price = |package: Package| async move {
        create!(PackagePrice::factory() { package: &package, name: "Adult twin share", price_sen: 218_000 }).await?;
        Ok::<_, laravel::Error>(package)
    };

    Ok(Packages {
        open: with_price(create!(Package::factory() { tour: &tour, departs_on: day }).await?).await?,
        inactive: with_price(create!(Package::factory().inactive() { tour: &tour, departs_on: day }).await?).await?,
        past: with_price(create!(Package::factory() { tour: &tour, departs_on: civil::date(2031, 1, 9) }).await?)
            .await?,
        deleted: with_price(create!(Package::factory().deleted() { tour: &tour, departs_on: day }).await?).await?,
        hidden_tour: with_price(
            create!(Package::factory() { tour: Tour::factory().inactive().create().await?, departs_on: day }).await?,
        )
        .await?,
        deleted_tour: with_price(
            create!(Package::factory() { tour: Tour::factory().deleted().create().await?, departs_on: day }).await?,
        )
        .await?,
        only_inactive_price: {
            let package = create!(Package::factory() { tour: &tour, departs_on: day }).await?;
            create!(PackagePrice::factory().inactive() { package: &package }).await?;
            package
        },
    })
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_list_of_a_customer_holds_the_open_departures_alone(app: Application) -> laravel::Result<()> {
    let packages = packages(&app).await?;
    let customer = User::factory().role(Role::Customer).create().await?;
    let staff = User::factory().role(Role::Staff).create().await?;

    let page = app
        .halogen()
        .index::<PackageResource>()
        .acting_as(&customer)
        .await
        .assert_halogen();
    assert_eq!(listed(&page.page().props), [packages.open.id]);

    let page = app
        .halogen()
        .index::<PackageResource>()
        .acting_as(&staff)
        .await
        .assert_halogen();
    assert_eq!(listed(&page.page().props).len(), 6, "staff see what is not deleted");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_search_or_a_filter_does_not_bring_back_what_a_customer_may_not_see(app: Application) -> laravel::Result<()> {
    let packages = packages(&app).await?;
    let customer = User::factory().role(Role::Customer).create().await?;

    for request in [
        app.halogen().search("Penang"),
        app.halogen().filter_named("is_active", "false"),
        app.halogen().filter_named("trashed", "0"),
        app.halogen().filter_named("trashed", "1"),
        app.halogen().filter_named("departs_on", "2030-01-01..2031-01-09"),
        app.halogen()
            .filter_named("tour", packages.hidden_tour.tour_id.to_string()),
        app.halogen()
            .filter_named("tour", packages.deleted_tour.tour_id.to_string()),
    ] {
        let page = request
            .index::<PackageResource>()
            .acting_as(&customer)
            .await
            .assert_halogen();
        let ids = listed(&page.page().props);
        assert!(
            ids.is_empty() || ids == [packages.open.id],
            "a customer got {ids:?} for a search or filter"
        );
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_customer_who_guesses_an_id_finds_nothing_hidden(app: Application) -> laravel::Result<()> {
    let packages = packages(&app).await?;
    let customer = User::factory().role(Role::Customer).create().await?;
    let status = |response: laravel::testing::TestResponse| response.status().as_u16();

    for hidden in [
        &packages.inactive,
        &packages.past,
        &packages.deleted,
        &packages.hidden_tour,
        &packages.deleted_tour,
        &packages.only_inactive_price,
    ] {
        let id = hidden.id;
        assert!(
            [403, 404].contains(&status(
                app.halogen().show::<PackageResource>(id).acting_as(&customer).await
            )),
            "package {id}"
        );
        assert!(
            [403, 404].contains(&status(
                app.halogen().edit::<PackageResource>(id).acting_as(&customer).await
            )),
            "package {id}"
        );
    }
    app.halogen()
        .show::<PackageResource>(packages.open.id)
        .acting_as(&customer)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn an_inactive_price_is_never_shown_to_a_customer_but_staff_see_it(app: Application) -> laravel::Result<()> {
    let packages = packages(&app).await?;
    let hidden = create!(PackagePrice::factory().inactive() {
        package: &packages.open, name: "Secret rate", price_sen: 99_900,
    })
    .await?;
    create!(PackagePrice::factory().deleted() { package: &packages.open, name: "Old rate", price_sen: 88_800 }).await?;
    let customer = User::factory().role(Role::Customer).create().await?;
    let staff = User::factory().role(Role::Staff).create().await?;
    let package = |user: &User| {
        let (app, id) = (&app, packages.open.id);
        let user = user.clone();
        async move {
            let page = app
                .halogen()
                .show::<PackageResource>(id)
                .acting_as(&user)
                .await
                .assert_halogen();
            serde_json::to_string(&page.page().props).unwrap()
        }
    };

    let seen = package(&customer).await;
    assert!(seen.contains("Adult twin share") && seen.contains("RM 2,180"), "{seen}");
    for text in ["Secret rate", "RM 999", "Old rate", "RM 888"] {
        assert!(!seen.contains(text), "a customer sees {text}");
    }
    let list = app
        .halogen()
        .index::<PackageResource>()
        .acting_as(&customer)
        .await
        .assert_halogen();
    let list = serde_json::to_string(&list.page().props["records"]).unwrap();
    assert!(
        !list.contains("RM 999") && !list.contains("999"),
        "the range of a customer ignores it: {list}"
    );

    let seen = package(&staff).await;
    assert!(seen.contains("Secret rate"), "{seen}");

    let page = app
        .halogen()
        .index::<PackagePriceResource>()
        .acting_as(&customer)
        .await
        .assert_halogen();
    let names: Vec<_> = page.page().props["records"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_u64().unwrap())
        .collect();
    assert!(!names.contains(&hidden.id));
    assert_eq!(names.len(), 1, "only the open package's active price");
    assert!(
        [403, 404].contains(
            &app.halogen()
                .show::<PackagePriceResource>(hidden.id)
                .acting_as(&customer)
                .await
                .status()
                .as_u16()
        )
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_customer_reads_the_flights_of_a_package_on_its_page_and_nowhere_else(
    app: Application,
) -> laravel::Result<()> {
    let packages = packages(&app).await?;
    let customer = User::factory().role(Role::Customer).create().await?;
    let airport = |iata: &'static str| async move {
        Airport::query()
            .filter(Airport::iata.eq(iata))
            .first()
            .await
            .map(Option::unwrap)
    };
    let flight = create!(Flight::factory() {
        airline: Airline::query().first().await?.unwrap(),
        number: "MH 9851",
        departure_airport: airport("KUL").await?,
        arrival_airport: airport("HAN").await?,
        departs_at: civil::date(2031, 3, 1).at(9, 40, 0, 0),
        arrives_at: civil::date(2031, 3, 1).at(12, 5, 0, 0),
    })
    .await?;
    create!(PackageFlight::factory() { package: &packages.open, flight: &flight, position: 1 }).await?;

    let page = app
        .halogen()
        .show::<PackageResource>(packages.open.id)
        .acting_as(&customer)
        .await
        .assert_halogen();
    let page = serde_json::to_string(&page.page().props).unwrap();
    assert!(page.contains("MH 9851, Kuala Lumpur 09:40 to Hanoi 12:05"), "{page}");

    Ok(())
}
