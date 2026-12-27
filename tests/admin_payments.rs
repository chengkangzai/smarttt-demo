//! Recording and deleting payments on a booking's page: the dialog asks how it was paid and when, never how much, and a
//! card is only ever its last four digits, which a bad value never comes back in.

use app::admin::booking_actions::{DeleteLatestPayment, PaymentInput, RecordBalance, RecordDeposit, RecordFull};
use app::admin::resources::BookingResource;
use app::models::{Booking, BookingGuest, Package, PackagePrice, Payment, PaymentKind, PaymentMethod, Role, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;

async fn manager() -> laravel::Result<User> {
    User::factory().role(Role::Manager).create().await
}

/// A booking of 3 guests at RM 1,000.
async fn booking() -> laravel::Result<Booking> {
    let package = Package::factory().create().await?;
    let price = create!(PackagePrice::factory() { package: &package, price_sen: 100_000, seats: 50 }).await?;
    let booking = create!(Booking::factory() { package: &package }).await?;
    for number in 0..3 {
        create!(BookingGuest::factory() { booking: &booking, package_price: &price, name: format!("Guest {number}"), price_sen: 100_000 }).await?;
    }

    Ok(booking)
}

fn by(method: PaymentMethod, digits: Option<&str>) -> PaymentInput {
    PaymentInput {
        method,
        card_last_four: digits.map(str::to_string),
        paid_at: None,
    }
}

async fn payments_of(booking: &Booking) -> laravel::Result<Vec<Payment>> {
    Payment::query()
        .filter(Payment::booking_id.eq(booking.id) & Payment::deleted_at.is_null())
        .order_by(Payment::id)
        .get()
        .await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_deposit_then_the_balance_are_recorded_from_the_page_with_amounts_the_server_works_out(
    app: Application,
) -> laravel::Result<()> {
    let manager = manager().await?;
    let booking = booking().await?;

    app.halogen()
        .call_action::<BookingResource, RecordDeposit>(booking.id, by(PaymentMethod::Card, Some("4242")))
        .acting_as(&manager)
        .await;
    app.halogen()
        .call_action::<BookingResource, RecordBalance>(booking.id, by(PaymentMethod::Cash, None))
        .acting_as(&manager)
        .await;

    let payments = payments_of(&booking).await?;
    assert_eq!(
        payments
            .iter()
            .map(|payment| (
                payment.kind,
                payment.method,
                payment.amount_sen,
                payment.card_last_four.as_deref(),
                payment.recorded_by_id
            ))
            .collect::<Vec<_>>(),
        [
            (
                PaymentKind::Deposit,
                PaymentMethod::Card,
                60_000,
                Some("4242"),
                manager.id
            ),
            (PaymentKind::Balance, PaymentMethod::Cash, 240_000, None, manager.id),
        ]
    );

    // The page shows the payments with a link to each receipt, and the amounts.
    let page = app
        .halogen()
        .show::<BookingResource>(booking.id)
        .acting_as(&manager)
        .await;
    let text = serde_json::to_string(&page.assert_halogen().page().props["record"]).unwrap();
    for expected in [
        format!("/payments/{}/receipt.pdf", payments[0].id),
        payments[1].number(),
        "RM 3,000".to_string(),
    ] {
        assert!(text.contains(&expected), "{expected}");
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_card_number_is_refused_in_the_dialog_and_never_comes_back(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let booking = booking().await?;

    for typed in ["4242424242424242", "4242 4242 4242 4242", "42424", "abcd", "123"] {
        let response = app
            .halogen()
            .call_action::<BookingResource, RecordFull>(booking.id, by(PaymentMethod::Card, Some(typed)))
            .acting_as(&manager)
            .await;

        assert!(
            matches!(response.status().as_u16(), 302 | 303 | 422),
            "{typed}: {}",
            response.status()
        );
        let said = response.text();
        let again = app
            .get(format!("/admin/bookings/{}", booking.id))
            .with_cookies_from(&response)
            .acting_as(&manager)
            .await
            .text();
        for body in [said, again] {
            assert!(!body.contains(typed), "{typed} came back");
            assert!(!body.contains("4242424242"), "a part of the number came back");
        }
    }
    assert!(payments_of(&booking).await?.is_empty());

    let ok = app
        .halogen()
        .call_action::<BookingResource, RecordFull>(booking.id, by(PaymentMethod::Card, Some("4242")))
        .acting_as(&manager)
        .await;
    assert!(matches!(ok.status().as_u16(), 200 | 302 | 303), "{}", ok.status());
    assert_eq!(payments_of(&booking).await?.len(), 1);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_dialog_asks_for_no_amount_and_for_no_whole_card(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let booking = booking().await?;

    let page = app
        .halogen()
        .show::<BookingResource>(booking.id)
        .acting_as(&manager)
        .await
        .assert_halogen();
    let actions = serde_json::to_string(&page.page().props["headerActions"]).unwrap();

    for forbidden in [
        "amount",
        "price",
        "total",
        "card_number",
        "cvv",
        "cvc",
        "expiry",
        "security",
    ] {
        assert!(
            !actions.contains(forbidden),
            "the payment dialog has a {forbidden} field: {actions}"
        );
    }
    assert!(actions.contains("card_last_four") && actions.contains("\"maxLength\":4"));

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_double_click_pays_once_and_a_deleted_booking_takes_no_payment(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let booking = booking().await?;

    for _ in 0..2 {
        app.halogen()
            .call_action::<BookingResource, RecordFull>(booking.id, by(PaymentMethod::Cash, None))
            .acting_as(&manager)
            .await;
    }
    assert_eq!(payments_of(&booking).await?.len(), 1);

    let gone = create!(Booking::factory().deleted() { package_id: booking.package_id }).await?;
    create!(BookingGuest::factory() { booking: &gone, package_price: PackagePrice::factory(), price_sen: 100_000 })
        .await?;
    app.halogen()
        .call_action::<BookingResource, RecordFull>(gone.id, by(PaymentMethod::Cash, None))
        .acting_as(&manager)
        .await;
    assert!(
        payments_of(&gone).await?.is_empty(),
        "a deleted booking takes no payment"
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_latest_payment_goes_first_and_the_booking_can_then_be_deleted(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let booking = booking().await?;
    app.halogen()
        .call_action::<BookingResource, RecordDeposit>(booking.id, by(PaymentMethod::Cash, None))
        .acting_as(&manager)
        .await;
    app.halogen()
        .call_action::<BookingResource, RecordBalance>(booking.id, by(PaymentMethod::Cash, None))
        .acting_as(&manager)
        .await;
    assert_eq!(payments_of(&booking).await?.len(), 2);

    app.halogen()
        .call_action::<BookingResource, halogen::action::DeleteAction>(booking.id, ())
        .acting_as(&manager)
        .await;
    assert!(
        Booking::find_or_fail(booking.id).await?.deleted_at.is_none(),
        "a booking with payments stays"
    );

    app.halogen()
        .call_action::<BookingResource, DeleteLatestPayment>(booking.id, ())
        .acting_as(&manager)
        .await;
    let left = payments_of(&booking).await?;
    assert_eq!(
        left.iter().map(|payment| payment.kind).collect::<Vec<_>>(),
        [PaymentKind::Deposit]
    );

    app.halogen()
        .call_action::<BookingResource, DeleteLatestPayment>(booking.id, ())
        .acting_as(&manager)
        .await;
    assert!(payments_of(&booking).await?.is_empty());

    app.halogen()
        .call_action::<BookingResource, halogen::action::DeleteAction>(booking.id, ())
        .acting_as(&manager)
        .await;
    assert!(Booking::find_or_fail(booking.id).await?.deleted_at.is_some());

    Ok(())
}
