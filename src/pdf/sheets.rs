//! What an invoice and a receipt say, read from a booking and a payment, and the place that checks who may have them.

use laravel::model::Relation;
use laravel::time::Timestamp;

use super::{Block, Sheet};
use crate::models::{Action, Area, Booking, Money, Package, Payment, Setting, User};

/// A day as a printed page writes it: "7 Feb 2027".
fn day(date: laravel::time::civil::Date) -> String {
    date.strftime("%-d %b %Y").to_string()
}

/// The day of an instant in Malaysia, where every booking is made.
fn day_in_malaysia(at: Timestamp) -> String {
    at.in_tz("Asia/Kuala_Lumpur")
        .map(|zoned| day(zoned.date()))
        .unwrap_or_else(|_| day(laravel::time::today()))
}

/// The agency at the head of a document: the site's name and contact details.
fn agency(setting: &Setting) -> (String, Vec<String>) {
    let mut lines = Vec::new();
    if let Some(address) = setting
        .company_address
        .as_deref()
        .filter(|address| !address.trim().is_empty())
    {
        lines.push(address.trim().to_string());
    }
    lines.push(format!("{}, {}", setting.company_phone, setting.company_email));

    (setting.site_name.clone(), lines)
}

/// The booking `user` may see, with everything a document reads loaded, or `None` for a booking that does not
/// exist, is deleted or is another customer's: the same answer for each, so a guess learns nothing.
pub async fn reachable_booking(user: Option<&User>, id: u64) -> laravel::Result<Option<Booking>> {
    let Some(user) = user else { return Ok(None) };
    if !user.may(Area::Bookings, Action::View) {
        return Ok(None);
    }

    Booking::reachable_by(Booking::query(), Some(user))
        .filter(Booking::id.eq(id))
        .with((Booking::guests, Booking::payments, Booking::package.with(Package::tour)))
        .first()
        .await
}

/// The payment `user` may see, with its booking. A customer's own payments, and none that was deleted.
pub async fn reachable_payment(user: Option<&User>, id: u64) -> laravel::Result<Option<(Payment, Booking)>> {
    let Some(user) = user else { return Ok(None) };
    if !user.may(Area::Payments, Action::View) {
        return Ok(None);
    }

    let payment = Payment::reachable_by(Payment::query(), Some(user))
        .filter(Payment::id.eq(id) & Payment::deleted_at.is_null())
        .first()
        .await?;
    let Some(payment) = payment else { return Ok(None) };
    let booking = reachable_booking(Some(user), payment.booking_id).await?;

    Ok(booking.map(|booking| (payment, booking)))
}

/// The invoice of a booking: the contact, the tour and its dates, each guest with the price they were given, and what
/// was paid and is left. The booking's guests, payments and package with its tour must be loaded.
pub async fn invoice(booking: &Booking) -> laravel::Result<Sheet> {
    let setting = Setting::current().await?;
    let (agency_name, agency_lines) = agency(&setting);
    Ok(Sheet {
        title: "Invoice".into(),
        number: booking.number(),
        date: day_in_malaysia(booking.created_at),
        agency_name,
        agency_lines,
        left: Block {
            heading: "Bill to".into(),
            lines: vec![booking.contact_name.clone(), booking.contact_phone.clone()],
        },
        right: tour_block(booking),
        table_head: ("Guest".into(), "Price".into()),
        table: booking
            .guests
            .iter()
            .map(|guest| (guest.name.clone(), Money::from_sen(guest.price_sen).to_string()))
            .collect(),
        totals: vec![
            ("Total".into(), booking.total().to_string()),
            ("Paid".into(), booking.paid().to_string()),
            ("Balance".into(), booking.balance().to_string()),
        ],
        notes: {
            let mut payments: Vec<&Payment> = booking.payments.iter().collect();
            payments.sort_by_key(|payment| payment.id);
            payments
                .into_iter()
                .map(|payment| {
                    format!(
                        "Received {} on {} ({}).",
                        Money::from_sen(payment.amount_sen),
                        day_in_malaysia(payment.paid_at),
                        payment.number()
                    )
                })
                .collect()
        },
    })
}

fn tour_block(booking: &Booking) -> Block {
    let tour = &booking.package.tour;

    Block {
        heading: "Tour".into(),
        lines: vec![
            format!("{} ({})", tour.name, tour.tour_code),
            format!(
                "Departs {}, returns {}",
                day(booking.package.departs_on),
                day(booking.package.returns_on(tour))
            ),
        ],
    }
}

/// The receipt of one payment: what was received and how, and what the booking still owes after it.
pub async fn receipt(payment: &Payment, booking: &Booking) -> laravel::Result<Sheet> {
    let setting = Setting::current().await?;
    let (agency_name, agency_lines) = agency(&setting);
    let how = match (payment.method, payment.card_last_four.as_deref()) {
        (crate::models::PaymentMethod::Card, Some(digits)) => format!("card ending {digits}"),
        (crate::models::PaymentMethod::Card, None) => "card".to_string(),
        (crate::models::PaymentMethod::Cash, _) => "cash".to_string(),
    };
    let kind = match payment.kind {
        crate::models::PaymentKind::Full => "Payment in full",
        crate::models::PaymentKind::Deposit => "Deposit",
        crate::models::PaymentKind::Balance => "Balance",
    };
    let paid_so_far = Money::sum(
        booking
            .payments
            .iter()
            .filter(|other| other.id <= payment.id)
            .map(|other| Money::from_sen(other.amount_sen)),
    )
    .unwrap_or(Money::from_sen(u32::MAX));

    let mut tour = tour_block(booking);
    tour.heading = format!("For invoice {}", booking.number());

    Ok(Sheet {
        title: "Receipt".into(),
        number: payment.number(),
        date: day_in_malaysia(payment.paid_at),
        agency_name,
        agency_lines,
        left: Block {
            heading: "Received from".into(),
            lines: vec![booking.contact_name.clone(), booking.contact_phone.clone()],
        },
        right: tour,
        table_head: ("Payment".into(), "Amount".into()),
        table: vec![(
            format!("{kind}, {how}"),
            Money::from_sen(payment.amount_sen).to_string(),
        )],
        totals: vec![
            ("Invoice total".into(), booking.total().to_string()),
            ("Paid to date".into(), paid_so_far.to_string()),
            (
                "Balance after this payment".into(),
                booking.total().minus(paid_so_far).to_string(),
            ),
        ],
        notes: Vec::new(),
    })
}
