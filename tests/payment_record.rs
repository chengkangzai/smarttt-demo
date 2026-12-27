//! Recording a payment: the kind decides the amount and the server works it out, under a lock on the booking. A
//! payment is never edited, a wrong one is deleted latest first, and a card is only ever its last four digits.

use app::models::{
    Booking, BookingGuest, NewPayment, Package, PackagePrice, Payment, PaymentKind, PaymentMethod, Role, Setting, User,
    card,
};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

async fn manager() -> laravel::Result<User> {
    User::factory().role(Role::Manager).create().await
}

/// A booking of `guests` guests at RM 1,000 each.
async fn booking_of(guests: usize) -> laravel::Result<Booking> {
    let package = Package::factory().create().await?;
    let price = create!(PackagePrice::factory() { package: &package, price_sen: 100_000, seats: 50 }).await?;
    let booking = create!(Booking::factory() { package: &package }).await?;
    for number in 0..guests {
        create!(BookingGuest::factory() { booking: &booking, package_price: &price, name: format!("Guest {number}"), price_sen: 100_000 }).await?;
    }

    Ok(booking)
}

fn pay(kind: PaymentKind) -> NewPayment {
    NewPayment {
        kind,
        method: PaymentMethod::Cash,
        card_last_four: None,
        paid_at: None,
    }
}

async fn loaded(id: u64) -> laravel::Result<Booking> {
    Booking::query()
        .with((Booking::guests, Booking::payments))
        .find_or_fail(id)
        .await
}

fn said(error: &laravel::Error) -> String {
    format!("{error:?}")
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_full_payment_is_the_whole_total_and_the_server_works_it_out(_app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let booking = booking_of(3).await?;

    let payment = Payment::record(&manager, booking.id, pay(PaymentKind::Full)).await?;

    assert_eq!(payment.amount_sen, 300_000);
    assert_eq!(payment.recorded_by_id, manager.id);
    assert_eq!(loaded(booking.id).await?.state(), app::models::BookingState::Paid);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_deposit_is_the_setting_per_guest_and_at_most_the_total(_app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    assert_eq!(
        Setting::current().await?.deposit_per_guest_sen,
        20_000,
        "RM 200 until the agency says otherwise"
    );

    let booking = booking_of(3).await?;
    let deposit = Payment::record(&manager, booking.id, pay(PaymentKind::Deposit)).await?;
    assert_eq!(deposit.amount_sen, 60_000, "RM 200 times 3 guests");
    assert_eq!(
        loaded(booking.id).await?.state(),
        app::models::BookingState::DepositPaid
    );

    // A deposit larger than the total is the total.
    create!(Setting::factory() { deposit_per_guest_sen: 4_000_000_u32 }).await?;
    let small = booking_of(2).await?;
    let capped = Payment::record(&manager, small.id, pay(PaymentKind::Deposit)).await?;
    assert_eq!(capped.amount_sen, 200_000);
    assert_eq!(loaded(small.id).await?.state(), app::models::BookingState::Paid);
    assert!(
        Payment::record(&manager, small.id, pay(PaymentKind::Balance))
            .await
            .is_err(),
        "nothing is left"
    );

    // A deposit per guest that overflows the sum is still the total.
    let mut setting = Setting::query().first().await?.expect("the row of the settings");
    setting.update().deposit_per_guest_sen(u32::MAX).await?;
    let large = booking_of(5).await?;
    assert_eq!(
        Payment::record(&manager, large.id, pay(PaymentKind::Deposit))
            .await?
            .amount_sen,
        500_000
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_balance_is_what_is_left_and_is_paid_once(_app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let booking = booking_of(3).await?;

    assert!(
        Payment::record(&manager, booking.id, pay(PaymentKind::Balance))
            .await
            .is_err(),
        "no deposit yet"
    );
    Payment::record(&manager, booking.id, pay(PaymentKind::Deposit)).await?;
    let balance = Payment::record(&manager, booking.id, pay(PaymentKind::Balance)).await?;
    assert_eq!(balance.amount_sen, 240_000);

    for again in [PaymentKind::Balance, PaymentKind::Full, PaymentKind::Deposit] {
        let refused = Payment::record(&manager, booking.id, pay(again))
            .await
            .expect_err("it is paid");
        assert!(!said(&refused).is_empty());
    }
    let booking = loaded(booking.id).await?;
    assert_eq!(booking.paid(), booking.total(), "never more than the total");
    assert_eq!(booking.balance().sen(), 0);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_second_full_and_a_full_after_a_deposit_are_refused(_app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let (first, second) = (booking_of(1).await?, booking_of(2).await?);

    Payment::record(&manager, first.id, pay(PaymentKind::Full)).await?;
    assert!(
        Payment::record(&manager, first.id, pay(PaymentKind::Full))
            .await
            .is_err()
    );
    Payment::record(&manager, second.id, pay(PaymentKind::Deposit)).await?;
    assert!(
        Payment::record(&manager, second.id, pay(PaymentKind::Full))
            .await
            .is_err()
    );
    assert!(
        Payment::record(&manager, second.id, pay(PaymentKind::Deposit))
            .await
            .is_err(),
        "a deposit only comes first"
    );
    assert_eq!(Payment::query().count().await?, 2);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn kinds_are_offered_only_when_they_apply(_app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let booking = booking_of(2).await?;
    assert_eq!(
        Payment::kinds_for(&loaded(booking.id).await?),
        [PaymentKind::Full, PaymentKind::Deposit]
    );

    Payment::record(&manager, booking.id, pay(PaymentKind::Deposit)).await?;
    assert_eq!(Payment::kinds_for(&loaded(booking.id).await?), [PaymentKind::Balance]);

    Payment::record(&manager, booking.id, pay(PaymentKind::Balance)).await?;
    assert_eq!(Payment::kinds_for(&loaded(booking.id).await?), []);

    let empty = booking_of(0).await?;
    assert_eq!(Payment::kinds_for(&loaded(empty.id).await?), [], "nothing to pay");
    assert!(
        Payment::record(&manager, empty.id, pay(PaymentKind::Full))
            .await
            .is_err()
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_deleted_booking_takes_no_payment(_app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let booking = booking_of(1).await?;
    Booking::remove(booking.id).await?;

    let refused = Payment::record(&manager, booking.id, pay(PaymentKind::Full)).await;

    assert!(refused.is_err());
    assert_eq!(Payment::query().count().await?, 0);
    assert!(
        Payment::record(&manager, 999_999, pay(PaymentKind::Full))
            .await
            .is_err()
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn payments_are_deleted_latest_first_and_a_booking_with_payments_stays(_app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let booking = booking_of(2).await?;
    let deposit = Payment::record(&manager, booking.id, pay(PaymentKind::Deposit)).await?;
    let balance = Payment::record(&manager, booking.id, pay(PaymentKind::Balance)).await?;

    let refused = Booking::remove(booking.id).await.expect_err("it has payments");
    assert!(said(&refused).contains("payments"), "{refused:?}");
    assert!(Booking::find_or_fail(booking.id).await?.deleted_at.is_none());

    let refused = Payment::remove(deposit.id).await.expect_err("the balance came later");
    assert!(said(&refused).contains("latest"), "{refused:?}");
    assert!(Payment::find_or_fail(deposit.id).await?.deleted_at.is_none());

    Payment::remove(balance.id).await?;
    assert_eq!(
        Kinds::of(booking.id).await?,
        [PaymentKind::Balance],
        "the balance is open again"
    );
    Payment::remove(deposit.id).await?;
    assert_eq!(Kinds::of(booking.id).await?, [PaymentKind::Full, PaymentKind::Deposit]);
    Booking::remove(booking.id).await?;

    Ok(())
}

struct Kinds;

impl Kinds {
    async fn of(id: u64) -> laravel::Result<Vec<PaymentKind>> {
        Ok(Payment::kinds_for(&loaded(id).await?))
    }
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn only_a_card_payment_may_hold_the_last_four_digits_and_nothing_longer(
    _app: Application,
) -> laravel::Result<()> {
    let manager = manager().await?;
    let booking = booking_of(1).await?;
    let by = |method, last_four: &str| NewPayment {
        kind: PaymentKind::Deposit,
        method,
        card_last_four: Some(last_four.to_string()),
        paid_at: None,
    };

    for typed in [
        "42424",
        "4242 4242 4242 4242",
        "4242424242424242",
        "4242-4242",
        "abcd",
        "123",
        "12 34",
        "４２４２",
        "4242\n4242",
        "123456789",
        "424",
    ] {
        let refused = Payment::record(&manager, booking.id, by(PaymentMethod::Card, typed)).await;
        let error = refused.expect_err("a card was taken");
        let said = said(&error);
        assert!(!said.contains(typed.trim()), "the value was repeated: {said}");
        assert!(!said.contains("4242 4242"), "{said}");
    }
    assert_eq!(Payment::query().count().await?, 0);

    let cash = Payment::record(&manager, booking.id, by(PaymentMethod::Cash, "4242")).await;
    assert!(cash.is_err(), "a cash payment has no card");

    let kept = Payment::record(&manager, booking.id, by(PaymentMethod::Card, " 4242 ")).await?;
    assert_eq!(kept.card_last_four.as_deref(), Some("4242"));
    let booking = booking_of(1).await?;
    let none = Payment::record(&manager, booking.id, by(PaymentMethod::Card, "")).await?;
    assert_eq!(none.card_last_four, None, "the digits are optional");

    Ok(())
}

#[test]
fn a_whole_number_in_a_text_is_seen_and_a_phone_number_or_a_date_is_not() {
    for number in [
        "4242 4242 4242 4242",
        "4242-4242-4242-4242",
        "4242424242424242",
        "paid 4000056655665556 ok",
        "378282246310005",
    ] {
        assert!(card::looks_like_a_number(number), "{number}");
    }
    for fine in [
        "+60 12-345 6789",
        "2027-03-01",
        "Room 1204, 3 guests",
        "0123456789",
        "",
        "RM 2,180.50",
    ] {
        assert!(!card::looks_like_a_number(fine), "{fine}");
    }
    assert_eq!(card::last_four("4242"), Ok(Some("4242".into())));
    assert_eq!(card::last_four("  "), Ok(None));
    assert!(card::last_four("42424").is_err());
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn no_column_of_the_database_is_meant_for_more_than_four_digits_of_a_card(
    _app: Application,
) -> laravel::Result<()> {
    let columns = db::query!(
        "SELECT table_name AS t, column_name AS c, character_maximum_length AS n FROM information_schema.columns \
         WHERE table_schema = DATABASE() AND (column_name LIKE '%card%' OR column_name LIKE '%cvv%' OR column_name LIKE '%cvc%' \
         OR column_name LIKE '%expiry%' OR column_name LIKE '%security_code%' OR column_name LIKE '%pan')"
    )
    .select()
    .await?;

    assert_eq!(columns.len(), 1, "only payments.card_last_four");
    let (table, column): (String, String) = (columns[0].try_get("t")?, columns[0].try_get("c")?);
    let length: i64 = columns[0].try_get("n")?;
    assert_eq!(
        (table.as_str(), column.as_str(), length),
        ("payments", "card_last_four", 4)
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_payment_dated_in_the_future_is_refused_and_one_in_the_past_is_kept(
    _app: Application,
) -> laravel::Result<()> {
    let manager = manager().await?;
    let booking = booking_of(1).await?;
    let at = |paid_at| NewPayment {
        paid_at: Some(paid_at),
        ..pay(PaymentKind::Deposit)
    };

    assert!(
        Payment::record(&manager, booking.id, at(laravel::now().timestamp() + 48.hours()))
            .await
            .is_err()
    );
    let earlier = laravel::now().timestamp() - 72.hours();
    let payment = Payment::record(&manager, booking.id, at(earlier)).await?;
    assert_eq!(payment.paid_at.as_second(), earlier.as_second());

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn who_may_record_or_delete_comes_from_the_permission_table(_app: Application) -> laravel::Result<()> {
    let booking = booking_of(1).await?;
    let (staff, customer) = (
        User::factory().role(Role::Staff).create().await?,
        User::factory().role(Role::Customer).create().await?,
    );

    assert!(
        Payment::record(&customer, booking.id, pay(PaymentKind::Full))
            .await
            .is_err()
    );
    let payment = Payment::record(&staff, booking.id, pay(PaymentKind::Full)).await?;
    use app::models::PaymentPolicy;
    assert!(
        !PaymentPolicy::delete(&staff, &payment).allowed(),
        "a Staff user may not delete a payment"
    );
    assert!(PaymentPolicy::delete(&manager().await?, &payment).allowed());
    assert!(
        !PaymentPolicy::update(&manager().await?, &payment).allowed(),
        "a payment is never edited"
    );

    Ok(())
}
