//! The demo's sample content has 14 bookings in every state with made-up people, dates counted from the reset, and no
//! price oversold. `demo:reset` clears the bookings and puts them back before and after the rows they refer to, whatever
//! a visitor added.

use std::collections::HashMap;

use app::models::{
    Booking, BookingGuest, BookingState, NewBooking, NewGuest, NewPayment, Package, PackagePrice, Payment, PaymentKind,
    PaymentMethod, Role, User,
};
use laravel::db;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};

fn at(utc: &str) -> Timestamp {
    utc.parse().unwrap()
}

async fn reset(app: &Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();

    Ok(())
}

async fn bookings() -> laravel::Result<Vec<Booking>> {
    Booking::query()
        .order_by(Booking::id)
        .with((Booking::guests, Booking::payments, Booking::package, Booking::customer))
        .get()
        .await
}

fn has_chinese(text: &str) -> bool {
    text.chars()
        .any(|character| ('\u{4e00}'..='\u{9fff}').contains(&character))
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn there_are_fourteen_bookings_in_every_state_some_of_them_the_demo_customers(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(at("2027-01-20T04:00:00Z"));
    reset(&app).await?;

    let all = bookings().await?;
    assert_eq!(all.len(), 14);
    let live: Vec<&Booking> = all.iter().filter(|booking| booking.deleted_at.is_none()).collect();
    let count = |state: BookingState| live.iter().filter(|booking| booking.state() == state).count();
    assert!(count(BookingState::Unpaid) >= 2, "unpaid");
    assert!(count(BookingState::DepositPaid) >= 2, "deposit paid");
    assert!(count(BookingState::Paid) >= 2, "paid");
    assert!(
        all.iter().any(|booking| booking.deleted_at.is_some()),
        "a deleted booking, for the Deleted filter"
    );

    let jamie = User::query()
        .filter(User::role.eq(Role::Customer))
        .first()
        .await?
        .expect("the demo customer");
    let theirs: Vec<&Booking> = all
        .iter()
        .filter(|booking| booking.customer_id == Some(jamie.id))
        .collect();
    assert!(theirs.len() >= 3, "the demo customer has {} bookings", theirs.len());
    for state in [BookingState::Unpaid, BookingState::DepositPaid, BookingState::Paid] {
        assert!(
            theirs.iter().any(|booking| booking.state() == state),
            "the customer has none {state:?}"
        );
    }
    for booking in &all {
        assert!(!booking.guests.is_empty(), "{} has no guests", booking.number());
        assert!(
            booking.paid().sen() <= booking.total().sen(),
            "{} is overpaid",
            booking.number()
        );
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_people_are_made_up_in_three_communities_and_their_numbers_cannot_be_real(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(at("2027-01-20T04:00:00Z"));
    reset(&app).await?;
    let all = bookings().await?;

    let names: Vec<&str> = all
        .iter()
        .flat_map(|booking| {
            std::iter::once(booking.contact_name.as_str()).chain(booking.guests.iter().map(|guest| guest.name.as_str()))
        })
        .collect();
    assert!(
        names
            .iter()
            .any(|name| name.contains(" binti ") || name.contains(" bin ")),
        "Malay names"
    );
    assert!(
        names
            .iter()
            .any(|name| name.contains(" a/l ") || name.contains(" a/p ")),
        "Indian Malaysian names"
    );
    assert!(
        names.iter().any(|name| has_chinese(name)),
        "names in Chinese characters"
    );
    assert!(
        names.iter().any(|name| name.split(' ').count() == 3
            && !has_chinese(name)
            && !name.contains('/')
            && !name.contains("bi")),
        "Chinese Malaysian names in Latin letters"
    );

    for booking in &all {
        assert!(
            booking.contact_phone.starts_with("+60 3-0000 01"),
            "{} has the number {}, which could be real",
            booking.number(),
            booking.contact_phone
        );
        assert!(app::models::check_phone(&booking.contact_phone).is_ok());
        assert!(!app::models::card::looks_like_a_number(&booking.contact_name));
    }
    for payment in Payment::query().get().await? {
        assert!(payment.card_last_four.as_deref().is_none_or(|digits| digits.len() == 4));
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_dates_are_counted_from_the_reset(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    for reset_at in ["2027-01-20T04:00:00Z", "2027-06-02T04:00:00Z"] {
        app.travel_to(at(reset_at));
        app.command("demo:reset").await.assert_successful();
        let now = laravel::now().timestamp();

        for booking in bookings().await? {
            let made = now.duration_since(booking.created_at).as_secs() / 86_400;
            assert!(
                (0..=90).contains(&made),
                "{} was made {made} days before the reset",
                booking.number()
            );
            assert!(booking.created_at <= now);
            for payment in &booking.payments {
                assert!(payment.paid_at <= now, "{} is dated after the reset", payment.number());
                assert!(
                    payment.paid_at >= booking.created_at,
                    "{} was paid before the booking",
                    payment.number()
                );
            }
            assert!(
                booking.package.departs_on >= Package::today(),
                "a booking of a departure that has left"
            );
        }
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn no_price_is_oversold_and_one_is_sold_out_for_the_tour_page_to_say_so(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2027-01-20T04:00:00Z"));
    reset(&app).await?;

    let taken = Booking::seats_taken_of(PackagePrice::query().pluck(PackagePrice::id).await?).await?;
    let mut sold_out = 0;
    for price in PackagePrice::query().get().await? {
        let seats_taken = taken.get(&price.id).copied().unwrap_or(0);
        assert!(
            seats_taken <= price.seats,
            "price {} has {seats_taken} guests for {} seats",
            price.id,
            price.seats
        );
        sold_out += usize::from(seats_taken == price.seats);
    }
    assert!(sold_out >= 1, "no price is sold out, so the tour page never says so");

    // Each guest carries the price of the row, not another.
    let prices: HashMap<u64, u32> = PackagePrice::query()
        .get()
        .await?
        .into_iter()
        .map(|price| (price.id, price.price_sen))
        .collect();
    for guest in BookingGuest::query().get().await? {
        assert_eq!(prices[&guest.package_price_id], guest.price_sen);
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_payments_are_what_the_rules_would_have_recorded(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2027-01-20T04:00:00Z"));
    reset(&app).await?;

    for booking in bookings().await? {
        let mut kinds: Vec<PaymentKind> = Vec::new();
        let mut paid = 0u32;
        let mut ordered: Vec<&Payment> = booking.payments.iter().collect();
        ordered.sort_by_key(|payment| payment.id);
        for payment in ordered {
            let expected = match payment.kind {
                PaymentKind::Full => booking.total().sen(),
                PaymentKind::Deposit => (20_000 * booking.guests.len() as u32).min(booking.total().sen()),
                PaymentKind::Balance => booking.total().sen() - paid,
            };
            assert_eq!(payment.amount_sen, expected, "{} {:?}", booking.number(), payment.kind);
            assert!(
                kinds.is_empty() || payment.kind == PaymentKind::Balance,
                "{}: a kind that does not follow",
                booking.number()
            );
            kinds.push(payment.kind);
            paid += payment.amount_sen;
        }
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_reset_clears_what_a_visitor_booked_and_paid_and_puts_the_sample_back(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(at("2027-01-20T04:00:00Z"));
    reset(&app).await?;
    let staff = User::query()
        .filter(User::role.eq(Role::Staff))
        .first()
        .await?
        .expect("staff");
    let price = PackagePrice::query()
        .filter(PackagePrice::seats.gt(8u32))
        .first()
        .await?
        .expect("a price with seats");

    // A visitor books, pays, and another is deleted with a payment gone: rows that refer to users and prices.
    let booking = Booking::make(
        &staff,
        NewBooking {
            package_id: price.package_id,
            customer_id: None,
            contact_name: "Visitor Example".into(),
            contact_phone: "+60 12-555 0100".into(),
            notes: None,
            guests: vec![NewGuest {
                package_price_id: price.id,
                name: "Visitor Example".into(),
            }],
        },
    )
    .await?;
    Payment::record(
        &staff,
        booking.id,
        NewPayment {
            kind: PaymentKind::Deposit,
            method: PaymentMethod::Cash,
            card_last_four: None,
            paid_at: None,
        },
    )
    .await?;
    let before = bookings().await?;
    assert_eq!(before.len(), 15);

    app.travel_to(laravel::now().timestamp() + (31 * 24).hours());
    app.get("/").await.assert_ok();

    let after = bookings().await?;
    assert_eq!(after.len(), 14, "the reset puts the sample back");
    assert!(after.iter().all(|booking| booking.contact_name != "Visitor Example"));
    assert!(Payment::query().filter(Payment::deleted_at.is_null()).count().await? > 0);
    assert_eq!(
        db::table("booking_guests").count().await?,
        after.iter().map(|booking| booking.guests.len() as u64).sum::<u64>()
    );
    // The ids start again from the new rows: nothing of the old ones is left over.
    assert!(after.iter().all(|booking| booking.package.deleted_at.is_none()));

    // Twice in a row gives the same 14.
    app.command("demo:reset").await.assert_successful();
    assert_eq!(bookings().await?.len(), 14);

    Ok(())
}
