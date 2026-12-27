//! No list or page runs a query for each row: the bookings list, a booking's page, the dashboard and the customer's
//! list run as many queries for 1 booking as for 6.

use std::sync::{Arc, Mutex};

use app::admin::resources::BookingResource;
use app::models::{Booking, BookingGuest, Package, PackagePrice, Payment, PaymentKind, Role, User};
use halogen::testing::prelude::*;
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;

async fn bookings(count: usize, customer: Option<&User>) -> laravel::Result<Vec<Booking>> {
    for table in ["payments", "booking_guests", "bookings", "package_prices", "packages"] {
        db::table(table).delete().await?;
    }
    let mut made = Vec::new();
    for _ in 0..count {
        let package = Package::factory().create().await?;
        let price = create!(PackagePrice::factory() { package: &package, seats: 20 }).await?;
        let booking = match customer {
            Some(customer) => create!(Booking::factory() { package: &package, customer_id: customer.id }).await?,
            None => create!(Booking::factory() { package: &package }).await?,
        };
        for _ in 0..3 {
            create!(BookingGuest::factory() { booking: &booking, package_price: &price, price_sen: 100_000_u32 })
                .await?;
        }
        create!(Payment::factory() { booking: &booking, kind: PaymentKind::Deposit, amount_sen: 60_000_u32 }).await?;
        made.push(booking);
    }

    Ok(made)
}

async fn queries_of(app: &Application, user: &User, path: &str) -> usize {
    queries_of_request(app, user, app.get(path)).await
}

async fn queries_of_request(app: &Application, user: &User, request: laravel::testing::TestRequest) -> usize {
    let _ = app;
    let seen = Arc::new(Mutex::new(0usize));
    let sink = Arc::clone(&seen);
    let on = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let flag = Arc::clone(&on);
    db::listen(move |_| {
        if flag.load(std::sync::atomic::Ordering::SeqCst) {
            *sink.lock().unwrap() += 1;
        }
    });
    request.acting_as(user).await.assert_ok();
    on.store(false, std::sync::atomic::Ordering::SeqCst);

    *seen.lock().unwrap()
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_bookings_list_runs_the_same_queries_for_one_booking_and_for_six(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let customer = User::factory().role(Role::Customer).create().await?;

    for (who, path) in [
        (&manager, "/admin/bookings"),
        (&customer, "/admin/bookings"),
        (&manager, "/admin"),
        (&customer, "/admin"),
    ] {
        let mut counts = Vec::new();
        for count in [1, 6] {
            bookings(count, Some(&customer)).await?;
            counts.push(queries_of(&app, who, path).await);
        }
        assert!(counts[0] > 1, "{path} runs {} queries", counts[0]);
        assert_eq!(counts[0], counts[1], "{path}: a query for each booking");
    }

    // A search and each filter, asked for as the panel's table asks.
    for kind in 0..4 {
        let mut counts = Vec::new();
        for count in [1, 6] {
            bookings(count, Some(&customer)).await?;
            let request = match kind {
                0 => app.halogen().search("Lim").index::<BookingResource>(),
                1 => app
                    .halogen()
                    .filter_named("state", "deposit_paid")
                    .index::<BookingResource>(),
                2 => app.halogen().filter_named("trashed", "1").index::<BookingResource>(),
                _ => app.halogen().filter_named("tour", "1").index::<BookingResource>(),
            };
            counts.push(queries_of_request(&app, &manager, request).await);
        }
        assert!(counts[0] > 1, "case {kind} runs {} queries", counts[0]);
        assert_eq!(counts[0], counts[1], "case {kind}: a query for each booking");
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_booking_page_runs_the_same_queries_for_one_guest_and_for_six(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let mut counts = Vec::new();

    for guests in [1, 6] {
        let made = bookings(1, None).await?;
        for _ in 1..guests {
            let price = PackagePrice::query().first().await?.expect("a price");
            create!(BookingGuest::factory() { booking: &made[0], package_price: &price, price_sen: 100_000_u32 })
                .await?;
            create!(Payment::factory() { booking: &made[0], kind: PaymentKind::Balance, amount_sen: 1_000_u32 })
                .await?;
        }
        counts.push(queries_of(&app, &manager, &format!("/admin/bookings/{}", made[0].id)).await);
    }

    assert_eq!(counts[0], counts[1], "a query for each guest or payment");

    Ok(())
}
