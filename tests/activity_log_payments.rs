//! A payment is written outside the booking's own columns, so recording one and deleting one each report it on the
//! booking's history, in the transaction of the action, with the receipt number, kind, method and amount.

use app::admin::booking_actions::{DeleteLatestPayment, PaymentInput, RecordDeposit, RecordFull};
use app::admin::resources::BookingResource;
use app::models::{ActivityEntry, Booking, BookingGuest, Package, PackagePrice, Payment, PaymentMethod, Role, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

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

fn by_card(digits: &str) -> PaymentInput {
    PaymentInput {
        method: PaymentMethod::Card,
        card_last_four: Some(digits.to_string()),
        paid_at: None,
    }
}

async fn history_of(booking: &Booking) -> laravel::Result<Vec<Value>> {
    Ok(ActivityEntry::query()
        .order_by(ActivityEntry::id)
        .get()
        .await?
        .iter()
        .map(|entry| serde_json::to_value(entry).expect("an entry is JSON"))
        .filter(|entry| {
            entry["resource"] == "bookings" && entry["record_key"].as_str() == Some(booking.id.to_string().as_str())
        })
        .collect())
}

/// What an entry reports, by field: the value before and the value after.
fn reported(entry: &Value, field: &str) -> (Value, Value) {
    let change = entry["changes"]
        .as_array()
        .and_then(|changes| changes.iter().find(|change| change["field"] == field))
        .unwrap_or_else(|| panic!("no {field} in {entry:#?}"));

    (change["old"].clone(), change["new"].clone())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn recording_a_deposit_reports_the_receipt_kind_method_and_amount_but_never_the_card(
    app: Application,
) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let booking = booking().await?;

    app.halogen()
        .call_action::<BookingResource, RecordDeposit>(booking.id, by_card("4242"))
        .acting_as(&manager)
        .await
        .assert_redirect();

    let payment = Payment::query().first().await?.expect("the payment");
    let history = history_of(&booking).await?;
    assert_eq!(history.len(), 1, "{history:#?}");
    let entry = &history[0];
    assert_eq!(entry["user_id"], manager.id);
    assert_eq!(reported(entry, "receipt"), (Value::Null, payment.number().into()));
    assert_eq!(reported(entry, "kind"), (Value::Null, "Deposit".into()));
    assert_eq!(reported(entry, "method"), (Value::Null, "Card".into()));
    assert_eq!(reported(entry, "amount"), (Value::Null, "RM 600".into()));
    assert!(!entry.to_string().contains("4242"), "{entry:#?}");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn deleting_a_payment_reports_the_same_four_values_going_away(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let booking = booking().await?;
    let panel = app.halogen();
    panel
        .call_action::<BookingResource, RecordDeposit>(booking.id, by_card("4242"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    let payment = Payment::query().first().await?.expect("the payment");

    panel
        .call_action::<BookingResource, DeleteLatestPayment>(booking.id, ())
        .acting_as(&manager)
        .await
        .assert_redirect();

    let history = history_of(&booking).await?;
    assert_eq!(history.len(), 2, "{history:#?}");
    let entry = &history[1];
    assert_eq!(entry["user_id"], manager.id);
    assert_eq!(reported(entry, "receipt"), (payment.number().into(), Value::Null));
    assert_eq!(reported(entry, "kind"), ("Deposit".into(), Value::Null));
    assert_eq!(reported(entry, "method"), ("Card".into(), Value::Null));
    assert_eq!(reported(entry, "amount"), ("RM 600".into(), Value::Null));
    assert!(!entry.to_string().contains("4242"), "{entry:#?}");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_refused_payment_leaves_nothing(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let booking = booking().await?;
    let panel = app.halogen();
    panel
        .call_action::<BookingResource, RecordDeposit>(booking.id, by_card("4242"))
        .acting_as(&manager)
        .await
        .assert_redirect();

    // A full payment only comes first, and a card's last four are only digits.
    let refused = panel
        .call_action::<BookingResource, RecordFull>(booking.id, by_card("4242"))
        .acting_as(&manager)
        .await;
    assert!(
        refused.status().as_u16() >= 400 || refused.status().as_u16() == 302,
        "{}",
        refused.status()
    );
    panel
        .call_action::<BookingResource, RecordDeposit>(booking.id, by_card("4242 4242 4242 4242"))
        .acting_as(&manager)
        .await;

    assert_eq!(Payment::query().count().await?, 1);
    assert_eq!(
        history_of(&booking).await?.len(),
        1,
        "only the deposit that was recorded"
    );

    Ok(())
}
