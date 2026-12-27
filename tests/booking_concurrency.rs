//! Two people at the same moment, on real connections: the last seat is sold once, a balance is paid once, and a
//! booking with a payment recorded at that moment is not deleted. A refreshed test database runs all of a test's
//! connections in one transaction, which would serialise them, so this file uses a database of its own that commits,
//! and runs its cases one after the other in a single test.

use app::admin::resources::PackageResource;
use app::models::{
    Booking, BookingGuest, NewBooking, NewGuest, NewPayment, Package, PackagePrice, Payment, PaymentKind,
    PaymentMethod, Role, User,
};
use laravel::db;
use laravel::model::create;
use laravel::task;
use laravel::testing::prelude::*;

/// The address of the test database with `_race` added to its name, so that it is a database of its own.
fn race_url() -> String {
    let url = std::env::var("DATABASE_URL").ok().or_else(|| {
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/.env"))
            .ok()?
            .lines()
            .find_map(|line| {
                line.strip_prefix("DATABASE_URL=")
                    .map(|url| url.trim_matches(['"', '\'']).to_string())
            })
    });
    let url = url.expect("DATABASE_URL is not set");

    format!("{url}_race")
}

fn real_connections() -> Application {
    app::testing::without_refresh()
        .with_env("AGENCY_FEATURES", "true")
        .with_env("DATABASE_URL", race_url())
        .create()
}

fn request(package: &Package, price: &PackagePrice) -> NewBooking {
    NewBooking {
        package_id: package.id,
        customer_id: None,
        contact_name: "Lim Wei Jie".into(),
        contact_phone: "+60 12-555 0101".into(),
        notes: None,
        guests: vec![NewGuest {
            package_price_id: price.id,
            name: "Lim Wei Jie".into(),
        }],
    }
}

async fn staff() -> laravel::Result<User> {
    User::factory().role(Role::Staff).create().await
}

/// A package with one price of `seats` seats at RM 2,180.
async fn departure(seats: u32) -> laravel::Result<(Package, PackagePrice)> {
    let package = Package::factory().create().await?;
    let price = create!(PackagePrice::factory() { package: &package, price_sen: 218_000, seats }).await?;

    Ok((package, price))
}

/// Runs `late` inside a transaction that had already read the database when `first` committed on another connection. The
/// panel runs each action in such a transaction, and MySQL then answers a plain read with what was there at the start.
async fn after<T>(
    first: impl Future<Output = laravel::Result<T>>,
    late: impl AsyncFnOnce() -> laravel::Result<()>,
) -> laravel::Result<laravel::Result<()>> {
    let (began, begun) = tokio::sync::oneshot::channel();
    let (committed, commit) = tokio::sync::oneshot::channel();
    let other = async {
        begun.await.expect("the transaction began");
        let made = first.await;
        committed.send(()).expect("the transaction waits");

        made
    };
    let ours = db::transaction(async |_| {
        Booking::query().count().await?;
        began.send(()).expect("the other change waits");
        commit.await.expect("the other change committed");

        // What was refused is the answer, not a failure of the transaction.
        Ok::<_, laravel::Error>(late().await)
    });
    let (made, answer) = task::join!(other, ours);
    made?;

    answer
}

/// A check in the panel's transaction sees what someone else committed a moment ago.
async fn a_check_sees_what_was_committed_after_its_transaction_began() -> laravel::Result<()> {
    let staff = staff().await?;
    let pay = |kind| NewPayment {
        kind,
        method: PaymentMethod::Cash,
        card_last_four: None,
        paid_at: None,
    };

    // A booking that was just paid is not deleted.
    let (package, price) = departure(9).await?;
    let id = Booking::make(&staff, request(&package, &price)).await?.id;
    let (actor, deposit) = (staff.clone(), pay(PaymentKind::Deposit));
    let answer = after(async move { Payment::record(&actor, id, deposit).await }, async || {
        Booking::remove(id).await
    })
    .await?;
    assert!(answer.is_err(), "a booking was deleted with a payment on it");

    // A deposit whose balance was just paid is not deleted.
    let deposit = Payment::query()
        .filter(Payment::booking_id.eq(id))
        .first_or_fail()
        .await?;
    let (actor, balance) = (staff.clone(), pay(PaymentKind::Balance));
    let answer = after(async move { Payment::record(&actor, id, balance).await }, async || {
        Payment::remove(deposit.id).await
    })
    .await?;
    assert!(answer.is_err(), "a deposit was deleted from under its balance");

    // A package that was just booked is not deleted, and its price is not removed.
    let (package, price) = departure(9).await?;
    let (actor, new) = (staff.clone(), request(&package, &price));
    let answer = after(async move { Booking::make(&actor, new).await }, async || {
        <PackageResource as halogen::ResourceHooks>::before_delete(&package, &staff).await
    })
    .await?;
    assert!(answer.is_err(), "a package was deleted with a booking on it");

    let (package, price) = departure(9).await?;
    let (actor, new, price_id) = (staff.clone(), request(&package, &price), price.id);
    let answer = after(
        async move { Booking::make(&actor, new).await },
        async || match BookingGuest::hold_price(price_id).await? {
            true => Err(laravel::abort(409)),
            false => Ok(()),
        },
    )
    .await?;
    assert!(answer.is_err(), "a price was removed with a guest on it");

    // A departure that was just deleted is not booked.
    let (package, price) = departure(9).await?;
    let new = request(&package, &price);
    let mut going = package.clone();
    let answer = after(
        async move { going.update().deleted_at(laravel::now()).await },
        async || Booking::make(&staff, new).await.map(|_| ()),
    )
    .await?;
    assert!(answer.is_err(), "a deleted departure was booked");

    Ok(())
}

fn one_won(results: &[bool]) -> bool {
    results.iter().filter(|won| **won).count() == 1
}

#[laravel::test(app = real_connections)]
async fn at_the_same_moment_a_seat_is_sold_once_and_a_balance_is_paid_once(app: Application) -> laravel::Result<()> {
    for round in 0..4 {
        app.command("migrate:fresh --force").await.assert_successful();

        // The last seat.
        let (package, price) = departure(1).await?;
        let (one, other) = (staff().await?, staff().await?);
        let (a, b) = task::join!(
            Booking::make(&one, request(&package, &price)),
            Booking::make(&other, request(&package, &price))
        );
        assert!(one_won(&[a.is_ok(), b.is_ok()]), "round {round}: {a:?} {b:?}");
        assert_eq!(BookingGuest::query().count().await?, 1, "round {round}");

        // The balance of a booking whose deposit was paid.
        let (package, price) = departure(5).await?;
        let booking = Booking::make(&one, request(&package, &price)).await?;
        let deposit = NewPayment {
            kind: PaymentKind::Deposit,
            method: PaymentMethod::Cash,
            card_last_four: None,
            paid_at: None,
        };
        Payment::record(&one, booking.id, deposit).await?;
        let balance = || NewPayment {
            kind: PaymentKind::Balance,
            method: PaymentMethod::Cash,
            card_last_four: None,
            paid_at: None,
        };
        let (a, b) = task::join!(
            Payment::record(&one, booking.id, balance()),
            Payment::record(&other, booking.id, balance())
        );
        assert!(one_won(&[a.is_ok(), b.is_ok()]), "round {round}: {a:?} {b:?}");
        let booking = Booking::query()
            .with((Booking::guests, Booking::payments))
            .find_or_fail(booking.id)
            .await?;
        assert_eq!(
            booking.paid(),
            booking.total(),
            "round {round}: the booking is paid exactly once"
        );

        // A full payment recorded twice.
        let booking = Booking::make(&one, request(&package, &price)).await?;
        let full = || NewPayment {
            kind: PaymentKind::Full,
            method: PaymentMethod::Cash,
            card_last_four: None,
            paid_at: None,
        };
        let (a, b) = task::join!(
            Payment::record(&one, booking.id, full()),
            Payment::record(&other, booking.id, full())
        );
        assert!(one_won(&[a.is_ok(), b.is_ok()]), "round {round}: {a:?} {b:?}");

        // A payment and the deletion of the booking, at once: the booking never ends up deleted with a payment.
        let booking = Booking::make(&one, request(&package, &price)).await?;
        let (paid, removed) = task::join!(Payment::record(&one, booking.id, full()), Booking::remove(booking.id));
        let booking = Booking::query()
            .with(Booking::payments)
            .find_or_fail(booking.id)
            .await?;
        assert!(
            !(booking.deleted_at.is_some() && !booking.payments.is_empty()),
            "round {round}: deleted with a payment ({paid:?}, {removed:?})"
        );
    }

    a_check_sees_what_was_committed_after_its_transaction_began().await
}
