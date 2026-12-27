//! A full card number is never kept: not in a column, not in a form, and not in a log. A bad value that is refused is
//! not written down on its way out either, whether the app logs a message or prints a request it could not read.

use std::sync::{Arc, Mutex};

use app::admin::booking_actions::{PaymentInput, RecordFull};
use app::admin::resources::BookingResource;
use app::models::{
    Booking, BookingGuest, NewPayment, Package, PackagePrice, Payment, PaymentKind, PaymentMethod, Role, User,
};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

/// Everything written to the log: the messages of each event and each field of it.
#[derive(Clone, Default)]
struct Written(Arc<Mutex<Vec<String>>>);

struct Say<'a>(&'a mut Vec<String>);

impl Visit for Say<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.0.push(format!("{}={value:?}", field.name()));
    }
}

impl Subscriber for Written {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, attributes: &Attributes<'_>) -> Id {
        let mut lines = Vec::new();
        attributes.record(&mut Say(&mut lines));
        self.0.lock().unwrap().extend(lines);

        Id::from_u64(1)
    }

    fn record(&self, _: &Id, values: &Record<'_>) {
        let mut lines = Vec::new();
        values.record(&mut Say(&mut lines));
        self.0.lock().unwrap().extend(lines);
    }

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut lines = Vec::new();
        event.record(&mut Say(&mut lines));
        self.0.lock().unwrap().extend(lines);
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

async fn booking() -> laravel::Result<Booking> {
    let package = Package::factory().create().await?;
    let price = create!(PackagePrice::factory() { package: &package, price_sen: 100_000, seats: 50 }).await?;
    let booking = create!(Booking::factory() { package: &package }).await?;
    create!(BookingGuest::factory() { booking: &booking, package_price: &price, price_sen: 100_000_u32 }).await?;

    Ok(booking)
}

const NUMBERS: [&str; 3] = ["4242424242424242", "4242 4242 4242 4242", "4242-4242-4242-4242"];

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_refused_card_is_not_written_to_the_log(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let booking = booking().await?;
    let written = Written::default();
    let _guard = tracing::subscriber::set_default(written.clone());

    for number in NUMBERS {
        let failed = Payment::record(
            &manager,
            booking.id,
            NewPayment {
                kind: PaymentKind::Full,
                method: PaymentMethod::Card,
                card_last_four: Some(number.into()),
                paid_at: None,
            },
        )
        .await;
        assert!(failed.is_err());
        tracing::info!(?failed, "a payment was refused");

        app.halogen()
            .call_action::<BookingResource, RecordFull>(
                booking.id,
                PaymentInput {
                    method: PaymentMethod::Card,
                    card_last_four: Some(number.into()),
                    paid_at: None,
                },
            )
            .acting_as(&manager)
            .await;
    }

    let log = written.0.lock().unwrap().join("\n");
    assert!(log.contains("a payment was refused"), "the log was not captured: {log}");
    assert!(!log.contains("4242424242"), "{log}");
    assert!(!log.contains("4242 4242"), "{log}");
    assert!(!log.contains("4242-4242"), "{log}");
    assert_eq!(Payment::query().count().await?, 0);

    Ok(())
}

#[test]
fn what_a_payment_request_prints_never_holds_the_card() {
    let request = NewPayment {
        kind: PaymentKind::Deposit,
        method: PaymentMethod::Card,
        card_last_four: Some("4242424242424242".into()),
        paid_at: None,
    };

    let printed = format!("{request:?}");

    assert!(!printed.contains("4242"), "{printed}");
    assert!(printed.contains("Deposit") && printed.contains("Card"));
}

/// Every `"name"` in the form of a page: the fields it asks for.
fn field_names(value: &serde_json::Value, found: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(name) = map.get("name").and_then(|name| name.as_str()) {
                found.push(name.to_string());
            }
            map.values().for_each(|inner| field_names(inner, found));
        }
        serde_json::Value::Array(items) => items.iter().for_each(|inner| field_names(inner, found)),
        _ => {}
    }
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn no_form_of_bookings_or_payments_asks_for_a_card_but_its_last_four(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let booking = booking().await?;
    let mut names = Vec::new();

    for path in [
        "/admin/bookings/create".to_string(),
        format!("/admin/bookings/{}/edit", booking.id),
        format!("/admin/bookings/{}", booking.id),
    ] {
        let page = app.get(&path).acting_as(&manager).await;
        field_names(&page.assert_halogen().page().props["resource"], &mut names);
        field_names(&page.assert_halogen().page().props["headerActions"], &mut names);
    }

    // "card" is the line of a payment that says "ending 4242"; "card_last_four" is the one field that is asked for.
    for name in names.iter().filter(|name| name.contains("card")) {
        assert!(["card", "card_last_four"].contains(&name.as_str()), "{name}: {names:?}");
    }
    for forbidden in ["cvv", "cvc", "expiry", "expires", "security", "pan", "number_on"] {
        assert!(
            !names.iter().any(|name| name.contains(forbidden)),
            "a field is called like {forbidden}: {names:?}"
        );
    }

    Ok(())
}
