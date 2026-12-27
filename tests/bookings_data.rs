//! The tables of SPEC.md, "Bookings and payments": their models, factories and relations, and the money sums.

use app::models::{Booking, BookingGuest, Money, Package, PackagePrice, Payment, PaymentKind, PaymentMethod, User};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_tables_exist_on_ashween_and_stay_empty(_app: Application) -> laravel::Result<()> {
    assert_eq!(Booking::query().count().await?, 0);
    assert_eq!(BookingGuest::query().count().await?, 0);
    assert_eq!(Payment::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_booking_holds_guests_with_the_price_they_were_given_and_payments(_app: Application) -> laravel::Result<()> {
    let package = Package::factory().create().await?;
    let price = create!(PackagePrice::factory() { package: &package, price_sen: 218_000, seats: 5 }).await?;
    let customer = User::factory().create().await?;
    let booking = create!(Booking::factory() { package: &package, customer_id: customer.id }).await?;
    create!(BookingGuest::factory() { booking: &booking, package_price: &price, name: "Lim Wei Jie", price_sen: 218_000 }).await?;
    create!(BookingGuest::factory() { booking: &booking, package_price: &price, name: "Siti Aminah", price_sen: 200_000 }).await?;
    create!(Payment::factory() { booking: &booking, kind: PaymentKind::Deposit, method: PaymentMethod::Card, amount_sen: 40_000, card_last_four: "4242" }).await?;

    let booking = Booking::query()
        .with((Booking::guests, Booking::payments, Booking::package, Booking::customer))
        .find_or_fail(booking.id)
        .await?;
    assert_eq!(booking.guests.len(), 2);
    assert_eq!(booking.payments.len(), 1);
    assert_eq!(booking.package.id, package.id);
    assert_eq!(booking.customer.as_ref().map(|user| user.id), Some(customer.id));
    assert_eq!(booking.payments[0].card_last_four.as_deref(), Some("4242"));
    assert_eq!(booking.total(), Money::from_sen(418_000));
    assert_eq!(booking.number(), format!("INV-{:06}", booking.id));
    assert_eq!(
        booking.payments[0].number(),
        format!("RE-{:06}", booking.payments[0].id)
    );

    Ok(())
}

#[laravel::test]
async fn the_database_keeps_a_package_that_has_a_booking(_app: Application) -> laravel::Result<()> {
    let booking = Booking::factory().create().await?;

    let removed = laravel::db::table("packages")
        .filter(laravel::db::col("id").eq(booking.package_id))
        .delete()
        .await;
    assert!(removed.is_err());

    Ok(())
}

#[test]
fn money_sums_and_differences_never_overflow_or_go_below_zero() {
    let sen = Money::from_sen;

    assert_eq!(Money::sum([sen(100), sen(250)]), Some(sen(350)));
    assert_eq!(Money::sum([sen(u32::MAX), sen(1)]), None);
    assert_eq!(Money::sum([]), Some(sen(0)));
    assert_eq!(sen(500).minus(sen(200)), sen(300));
    assert_eq!(sen(200).minus(sen(500)), sen(0), "never below zero");
    assert_eq!(sen(u32::MAX).times(2), None);
    assert_eq!(sen(20_000).times(3), Some(sen(60_000)));
}
