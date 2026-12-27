//! What a booking holds in place. A package with bookings can't be deleted or moved to another tour, a price with guests
//! can't be removed, and its seats can't go below the seats taken. A deleted booking still holds its package, and the
//! rules hold for one record, for several at once and for a request that skips the screen. A package that sold nothing
//! is edited as ever.

use app::admin::resources::PackageResource;
use app::models::{Booking, BookingGuest, Package, PackagePrice, Role, Tour, User};
use halogen::action::{DeleteAction, DeleteBulkAction};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn manager() -> laravel::Result<User> {
    User::factory().role(Role::Manager).create().await
}

struct Sold {
    tour: Tour,
    package: Package,
    price: PackagePrice,
    spare: PackagePrice,
}

/// A package with two prices, "Adult" of 5 seats with `sold` guests booked, and "Child" that nobody took. The guests
/// are in a booking that is deleted when `deleted` is set.
async fn sold(count: usize, deleted: bool) -> laravel::Result<Sold> {
    let tour = Tour::factory().create().await?;
    let package = create!(Package::factory() { tour: &tour }).await?;
    let price =
        create!(PackagePrice::factory() { package: &package, name: "Adult", price_sen: 100_000, seats: 5 }).await?;
    let spare =
        create!(PackagePrice::factory() { package: &package, name: "Child", price_sen: 50_000, seats: 3 }).await?;
    if count > 0 {
        let booking = if deleted {
            create!(Booking::factory().deleted() { package: &package }).await?
        } else {
            create!(Booking::factory() { package: &package }).await?
        };
        for _ in 0..count {
            create!(BookingGuest::factory() { booking: &booking, package_price: &price, price_sen: 100_000 }).await?;
        }
    }

    Ok(Sold {
        tour,
        package,
        price,
        spare,
    })
}

fn form(tour_id: u64, prices: Value) -> Value {
    json!({
        "tour_id": tour_id,
        "departs_on": "2031-02-04",
        "is_active": true,
        "live_prices": prices,
        "package_flights": [],
    })
}

fn rows(sold: &Sold, adult_seats: u32) -> Value {
    json!([
        {"id": sold.price.id, "name": "Adult", "price_sen": 1000, "seats": adult_seats, "is_active": true},
        {"id": sold.spare.id, "name": "Child", "price_sen": 500, "seats": 3, "is_active": true},
    ])
}

async fn is_deleted(package: &Package) -> laravel::Result<bool> {
    Ok(Package::find_or_fail(package.id).await?.deleted_at.is_some())
}

async fn said_after(app: &Application, user: &User, response: &laravel::testing::TestResponse) -> String {
    app.get("/admin/packages")
        .with_cookies_from(response)
        .acting_as(user)
        .await
        .text()
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_package_with_bookings_stays_and_says_why_even_when_the_bookings_are_deleted(
    app: Application,
) -> laravel::Result<()> {
    let manager = manager().await?;
    let (live, in_the_trash, free) = (sold(1, false).await?, sold(1, true).await?, sold(0, false).await?);

    for package in [&live.package, &in_the_trash.package] {
        let response = app
            .halogen()
            .call_action::<PackageResource, DeleteAction>(package.id, ())
            .acting_as(&manager)
            .await;
        assert!(!is_deleted(package).await?, "package {} was deleted", package.id);
        let said = said_after(&app, &manager, &response).await;
        assert!(
            said.contains("This package has bookings, so it can't be deleted."),
            "{said}"
        );
    }

    // The screen still offers Delete, so that a click says why it stays.
    let page = app
        .halogen()
        .index::<PackageResource>()
        .acting_as(&manager)
        .await
        .assert_halogen();
    let offered = &page.page().props["recordActions"][live.package.id.to_string()];
    assert!(offered.get("delete").is_some(), "{offered}");

    // Several at once: the free one goes, the others stay, and the message says so.
    let response = app
        .halogen()
        .call_bulk_action::<PackageResource, DeleteBulkAction>(
            [live.package.id, in_the_trash.package.id, free.package.id],
            (),
        )
        .acting_as(&manager)
        .await;
    assert_eq!(
        (
            is_deleted(&live.package).await?,
            is_deleted(&in_the_trash.package).await?,
            is_deleted(&free.package).await?
        ),
        (false, false, true)
    );
    assert!(said_after(&app, &manager, &response).await.contains("has bookings"));

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_package_with_bookings_cannot_move_to_another_tour(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let (live, in_the_trash) = (sold(1, false).await?, sold(1, true).await?);
    let elsewhere = Tour::factory().create().await?;

    for sold in [&live, &in_the_trash] {
        let response = app
            .halogen()
            .update_raw::<PackageResource>(sold.package.id, form(elsewhere.id, rows(sold, 5)))
            .acting_as(&manager)
            .await;

        response.assert_unprocessable();
        assert!(
            response
                .text()
                .contains("has bookings, so it can't move to another tour"),
            "{}",
            response.text()
        );
        assert_eq!(Package::find_or_fail(sold.package.id).await?.tour_id, sold.tour.id);
    }

    // The same tour, a new day and a new price: still saved.
    let mut body = form(live.tour.id, rows(&live, 5));
    body["departs_on"] = json!("2031-03-04");
    app.halogen()
        .update_raw::<PackageResource>(live.package.id, body)
        .acting_as(&manager)
        .await
        .assert_redirect_contains("/edit");
    assert_eq!(
        Package::find_or_fail(live.package.id).await?.departs_on.to_string(),
        "2031-03-04"
    );

    // A package that sold nothing moves as ever.
    let free = sold_nothing().await?;
    app.halogen()
        .update_raw::<PackageResource>(free.package.id, form(elsewhere.id, rows(&free, 5)))
        .acting_as(&manager)
        .await
        .assert_redirect_contains("/edit");
    assert_eq!(Package::find_or_fail(free.package.id).await?.tour_id, elsewhere.id);

    Ok(())
}

async fn sold_nothing() -> laravel::Result<Sold> {
    sold(0, false).await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_price_with_guests_cannot_be_removed_and_one_without_can(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let live = sold(2, false).await?;

    // Adult has guests and is left out of the form.
    let response = app
        .halogen()
        .update_raw::<PackageResource>(
            live.package.id,
            form(
                live.tour.id,
                json!([{"id": live.spare.id, "name": "Child", "price_sen": 500, "seats": 3, "is_active": true}]),
            ),
        )
        .acting_as(&manager)
        .await;
    response.assert_unprocessable();
    assert!(
        response.text().contains("has guests, so it can't be removed"),
        "{}",
        response.text()
    );
    assert!(PackagePrice::find(live.price.id).await?.is_some());

    // Child has none, and goes.
    app.halogen()
        .update_raw::<PackageResource>(
            live.package.id,
            form(
                live.tour.id,
                json!([{"id": live.price.id, "name": "Adult", "price_sen": 1000, "seats": 5, "is_active": true}]),
            ),
        )
        .acting_as(&manager)
        .await
        .assert_redirect_contains("/edit");
    assert!(PackagePrice::find(live.spare.id).await?.is_none());

    // A price whose guests are in a deleted booking stays too: the booking can come back.
    let in_the_trash = sold(2, true).await?;
    let response = app
        .halogen()
        .update_raw::<PackageResource>(
            in_the_trash.package.id,
            form(in_the_trash.tour.id, json!([{"id": in_the_trash.spare.id, "name": "Child", "price_sen": 500, "seats": 3, "is_active": true}])),
        )
        .acting_as(&manager)
        .await;
    response.assert_unprocessable();
    assert!(PackagePrice::find(in_the_trash.price.id).await?.is_some());

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_seats_of_a_price_cannot_go_below_the_seats_taken(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let live = sold(3, false).await?;

    let response = app
        .halogen()
        .update_raw::<PackageResource>(live.package.id, form(live.tour.id, rows(&live, 2)))
        .acting_as(&manager)
        .await;
    response.assert_unprocessable();
    assert!(
        response
            .text()
            .contains("3 seats are taken, so the seats can't be fewer than 3"),
        "{}",
        response.text()
    );
    assert_eq!(PackagePrice::find_or_fail(live.price.id).await?.seats, 5);

    for seats in [3, 4, 100] {
        app.halogen()
            .update_raw::<PackageResource>(live.package.id, form(live.tour.id, rows(&live, seats)))
            .acting_as(&manager)
            .await
            .assert_redirect_contains("/edit");
        assert_eq!(PackagePrice::find_or_fail(live.price.id).await?.seats, seats);
    }

    // The seats of a deleted booking are free, so they count for nothing.
    let freed = sold(3, true).await?;
    app.halogen()
        .update_raw::<PackageResource>(freed.package.id, form(freed.tour.id, rows(&freed, 1)))
        .acting_as(&manager)
        .await
        .assert_redirect_contains("/edit");
    assert_eq!(PackagePrice::find_or_fail(freed.price.id).await?.seats, 1);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn editing_a_package_without_touching_sold_rows_still_works(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let live = sold(3, false).await?;

    // Another price changes its name and amount, a new one is added, and Adult is untouched.
    let prices = json!([
        {"id": live.price.id, "name": "Adult", "price_sen": 1000, "seats": 5, "is_active": true},
        {"id": live.spare.id, "name": "Child, no bed", "price_sen": 400, "seats": 6, "is_active": false},
        {"name": "Infant", "price_sen": 100, "seats": 2, "is_active": true},
    ]);
    app.halogen()
        .update_raw::<PackageResource>(live.package.id, form(live.tour.id, prices))
        .acting_as(&manager)
        .await
        .assert_redirect_contains("/edit");

    assert_eq!(PackagePrice::find_or_fail(live.spare.id).await?.name, "Child, no bed");
    assert_eq!(
        PackagePrice::query()
            .filter(PackagePrice::package_id.eq(live.package.id))
            .count()
            .await?,
        3
    );

    Ok(())
}
