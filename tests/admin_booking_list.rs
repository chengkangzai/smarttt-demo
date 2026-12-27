//! The bookings list: its columns in the order of the spec, a search by contact, guest and number, and the filters for
//! tour, state, departure dates and deleted.

use app::admin::resources::BookingResource;
use app::models::{Booking, BookingGuest, Package, PackagePrice, Payment, PaymentKind, Role, Tour, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::civil;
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

struct Made {
    bali: Booking,
    hanoi: Booking,
    paris: Booking,
    trashed: Booking,
}

/// Four bookings: Bali unpaid, Hanoi with a deposit, Paris paid in full, and a deleted one.
async fn bookings() -> laravel::Result<Made> {
    let make = |tour: &'static str, day: civil::Date, contact: &'static str, guest: &'static str, deleted: bool| async move {
        let tour = create!(Tour::factory() { name: tour }).await?;
        let package = create!(Package::factory() { tour: &tour, departs_on: day }).await?;
        let price = create!(PackagePrice::factory() { package: &package, seats: 20 }).await?;
        let booking = if deleted {
            create!(Booking::factory().deleted() { package: &package, contact_name: contact }).await?
        } else {
            create!(Booking::factory() { package: &package, contact_name: contact }).await?
        };
        create!(BookingGuest::factory() { booking: &booking, package_price: &price, name: guest, price_sen: 100_000_u32 }).await?;

        Ok::<_, laravel::Error>(booking)
    };
    let bali = make("Bali", civil::date(2031, 2, 1), "Nurul Aina", "Ahmad Faizal", false).await?;
    let hanoi = make("Hanoi", civil::date(2031, 3, 1), "Tan Mei Ling", "Lim Wei Jie", false).await?;
    let paris = make(
        "Paris",
        civil::date(2031, 4, 1),
        "Kumar Rajan",
        "Priya Subramaniam",
        false,
    )
    .await?;
    let trashed = make("Rome", civil::date(2031, 5, 1), "Gan Hui Min", "Ooi Kah Wai", true).await?;
    create!(Payment::factory() { booking: &hanoi, kind: PaymentKind::Deposit, amount_sen: 20_000_u32 }).await?;
    create!(Payment::factory() { booking: &paris, kind: PaymentKind::Full, amount_sen: 100_000_u32 }).await?;

    Ok(Made {
        bali,
        hanoi,
        paris,
        trashed,
    })
}

async fn manager() -> laravel::Result<User> {
    User::factory().role(Role::Manager).create().await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_columns_follow_the_spec(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    bookings().await?;

    let page = app
        .halogen()
        .index::<BookingResource>()
        .acting_as(&manager)
        .await
        .assert_halogen();
    let columns: Vec<&str> = page.page().props["resource"]["table"]["columns"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|column| column["label"].as_str())
        .collect();

    assert_eq!(
        columns,
        [
            "Number",
            "Tour",
            "Departure",
            "Contact",
            "Guests",
            "Total",
            "Balance",
            "State"
        ]
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_search_finds_a_contact_a_guest_and_a_number(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let made = bookings().await?;
    let search = |text: &'static str| {
        let (app, manager) = (&app, &manager);
        async move {
            let page = app
                .halogen()
                .search(text)
                .index::<BookingResource>()
                .acting_as(manager)
                .await
                .assert_halogen();
            listed(&page.page().props)
        }
    };

    assert_eq!(search("Tan Mei").await, [made.hanoi.id], "a contact");
    assert_eq!(search("faizal").await, [made.bali.id], "a guest, whatever the case");
    assert_eq!(search("Subramaniam").await, [made.paris.id]);
    assert_eq!(
        search("0000").await,
        Vec::<u64>::new(),
        "a number is exact, not a part of one"
    );
    let number = Box::leak(made.paris.number().into_boxed_str());
    assert_eq!(search(number).await, [made.paris.id], "the invoice number");
    let plain = Box::leak(made.paris.id.to_string().into_boxed_str());
    assert!(search(plain).await.contains(&made.paris.id), "the bare number");
    assert_eq!(search("nobody of that name").await, Vec::<u64>::new());
    // % and _ stand for themselves.
    assert_eq!(search("%").await, Vec::<u64>::new());

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_filters_keep_the_bookings_of_a_tour_a_state_departure_dates_and_the_deleted(
    app: Application,
) -> laravel::Result<()> {
    let manager = manager().await?;
    let made = bookings().await?;
    let with = |name: &'static str, value: String| {
        let (app, manager) = (&app, &manager);
        async move {
            let page = app
                .halogen()
                .filter_named(name, value)
                .index::<BookingResource>()
                .acting_as(manager)
                .await
                .assert_halogen();
            listed(&page.page().props)
        }
    };
    let hanoi_tour = made.hanoi.package_id;
    let tour_of =
        |package_id: u64| async move { Package::find_or_fail(package_id).await.map(|package| package.tour_id) };

    assert_eq!(with("state", "unpaid".into()).await, [made.bali.id]);
    assert_eq!(with("state", "deposit_paid".into()).await, [made.hanoi.id]);
    assert_eq!(with("state", "paid".into()).await, [made.paris.id]);
    assert_eq!(
        with("tour", tour_of(hanoi_tour).await?.to_string()).await,
        [made.hanoi.id]
    );
    assert_eq!(
        with("trashed", "1".into()).await,
        [made.bali.id, made.hanoi.id, made.paris.id, made.trashed.id],
        "with the deleted"
    );
    assert_eq!(with("trashed", "0".into()).await, [made.trashed.id], "only the deleted");
    let page = app
        .halogen()
        .index::<BookingResource>()
        .acting_as(&manager)
        .await
        .assert_halogen();
    assert_eq!(
        listed(&page.page().props),
        [made.bali.id, made.hanoi.id, made.paris.id],
        "the list leaves the deleted out"
    );
    let departs = |from: &str, until: &str| {
        let (app, manager) = (&app, &manager);
        let query = format!("filter[departs][from]={from}&filter[departs][until]={until}");
        async move {
            let page = app
                .get(format!("/admin/bookings?{query}"))
                .acting_as(manager)
                .await
                .assert_halogen();
            listed(&page.page().props)
        }
    };
    assert_eq!(departs("2031-02-15", "2031-03-15").await, [made.hanoi.id]);
    assert_eq!(
        departs("2031-02-01", "2031-04-01").await,
        [made.bali.id, made.hanoi.id, made.paris.id]
    );
    assert_eq!(departs("2032-01-01", "2032-12-31").await, Vec::<u64>::new());

    Ok(())
}
