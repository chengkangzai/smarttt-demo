//! What a booking's page does with its payments, and the restore that asks for seats again. Each action runs the one
//! place that makes the change, so a click, a direct request and a test all meet the same rules.

use halogen::events::ActionChange;
use halogen::form::{DateTimePicker, Select, TextInput};
use halogen::{Action, ActionDefinition, ActionResult, BulkAction, Color, HasLabel, Icon, Input, Width, action};
use laravel::auth::Access;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{
    Action as Permission, Area, Booking, BookingPolicy, Money, NewPayment, Payment, PaymentKind, PaymentMethod,
    PaymentPolicy, User,
};

/// How it was paid and when. The kind is the action's and the amount is the server's, so neither is asked for.
#[derive(Input, Serialize, Deserialize)]
pub struct PaymentInput {
    pub method: PaymentMethod,
    /// The last four digits of the card, never more.
    pub card_last_four: Option<String>,
    /// When it was received. Now, when it is left empty.
    pub paid_at: Option<Timestamp>,
}

fn applies(booking: &Booking, kind: PaymentKind) -> bool {
    Payment::kinds_for(booking).contains(&kind)
}

async fn authorize(user: &User, booking: &Booking) -> laravel::Result<Access> {
    let create = PaymentPolicy::create(user);
    if !create.allowed() {
        return Ok(create);
    }

    Ok(BookingPolicy::view(user, booking))
}

/// Reports a payment on the booking's history, since it is written outside the booking's own columns: what it was, going
/// in when it is recorded and going out when it is deleted. Never the card digits.
fn report(payment: &Payment, recorded: bool) -> laravel::Result<()> {
    let shown = |text: String| {
        if recorded {
            (Value::Null, text.into())
        } else {
            (text.into(), Value::Null)
        }
    };
    let fields = [
        ("receipt", "Receipt", payment.number()),
        ("kind", "Kind", payment.kind.label().text()),
        ("method", "Method", payment.method.label().text()),
        ("amount", "Amount", Money::from_sen(payment.amount_sen).to_string()),
    ];
    for (name, label, text) in fields {
        let (old, new) = shown(text);
        action::changed(ActionChange::new(name, label, old, new))?;
    }

    Ok(())
}

async fn record(
    booking: &Booking,
    user: &User,
    kind: PaymentKind,
    input: PaymentInput,
) -> laravel::Result<ActionResult> {
    let payment = Payment::record(
        user,
        booking.id,
        NewPayment {
            kind,
            method: input.method,
            card_last_four: input.card_last_four,
            paid_at: input.paid_at,
        },
    )
    .await?;
    report(&payment, true)?;

    Ok(ActionResult::success(format!(
        "Recorded {} as {}.",
        Money::from_sen(payment.amount_sen),
        payment.number()
    )))
}

/// The dialog that records a payment of one kind. A kind that doesn't apply to the booking has no button.
macro_rules! record_payment {
    ($name:ident, $kind:expr, $label:literal, $says:expr) => {
        #[derive(Action)]
        pub struct $name;

        impl Action for $name {
            type Model = Booking;
            type User = User;
            type Input = PaymentInput;

            fn definition(
                definition: ActionDefinition<Booking, PaymentInput>,
            ) -> ActionDefinition<Booking, PaymentInput> {
                definition
                    .label($label)
                    .icon(Icon::Banknote)
                    .schema((
                        Select::new(PaymentInput::method).enum_options().required(),
                        TextInput::new(PaymentInput::card_last_four)
                            .label("Last four digits of the card")
                            .max_length(4)
                            .helper_text("Only the last four digits. Never the whole number."),
                        DateTimePicker::new(PaymentInput::paid_at)
                            .label("Received")
                            .helper_text("Leave empty for now."),
                    ))
                    .fill_with(|_: &Booking, _: &User| PaymentInput {
                        method: PaymentMethod::Cash,
                        card_last_four: None,
                        paid_at: None,
                    })
                    .modal_heading("Record payment")
                    .modal_description_with($says)
                    .modal_submit_action_label("Record payment")
                    .modal_width(Width::Medium)
                    .visible_with(|booking: &Booking| applies(booking, $kind))
            }

            async fn authorize(user: &User, booking: &Booking) -> laravel::Result<Access> {
                authorize(user, booking).await
            }

            async fn handle(booking: &mut Booking, user: &User, input: PaymentInput) -> laravel::Result<ActionResult> {
                record(booking, user, $kind, input).await
            }
        }
    };
}

record_payment!(
    RecordFull,
    PaymentKind::Full,
    "Record full payment",
    |booking: &Booking| format!("The whole total, {}, is recorded as paid in full.", booking.total())
);
record_payment!(RecordDeposit, PaymentKind::Deposit, "Record deposit", |_: &Booking| {
    "The deposit is the deposit per guest of the site settings times the guests, and at most the total.".to_string()
});
record_payment!(
    RecordBalance,
    PaymentKind::Balance,
    "Record balance",
    |booking: &Booking| format!("What is left, {}, is recorded as the balance.", booking.balance())
);

/// Deletes the latest payment of a booking, which is the only one that goes: payments are deleted latest first.
#[derive(Action)]
pub struct DeleteLatestPayment;

impl Action for DeleteLatestPayment {
    type Model = Booking;
    type User = User;
    type Input = ();

    fn definition(definition: ActionDefinition<Booking, ()>) -> ActionDefinition<Booking, ()> {
        definition
            .label("Delete latest payment")
            .icon(Icon::Trash)
            .color(Color::Danger)
            .requires_confirmation()
            .modal_description("Use this when the latest payment was recorded by mistake.")
            .visible_with(|booking: &Booking| !booking.payments.is_empty())
    }

    async fn authorize(user: &User, booking: &Booking) -> laravel::Result<Access> {
        let allowed = user.may(Area::Payments, Permission::Delete);
        Ok(match allowed {
            true => BookingPolicy::view(user, booking),
            false => Access::deny("You may not delete payments."),
        })
    }

    async fn handle(booking: &mut Booking, _user: &User, _input: ()) -> laravel::Result<ActionResult> {
        let latest = Payment::query()
            .filter(Payment::booking_id.eq(booking.id) & Payment::deleted_at.is_null())
            .order_by(Payment::id.desc())
            .first()
            .await?
            .ok_or_else(|| laravel::abort_with(409, "This booking has no payment to delete."))?;
        Payment::remove(latest.id).await?;
        report(&latest, false)?;

        Ok(ActionResult::success(format!("Deleted {}.", latest.number())))
    }
}

/// Brings a booking back, which asks for its seats again.
#[derive(Action)]
pub struct RestoreBooking;

impl Action for RestoreBooking {
    type Model = Booking;
    type User = User;
    type Input = ();

    fn definition(definition: ActionDefinition<Booking, ()>) -> ActionDefinition<Booking, ()> {
        definition
            .label("Restore")
            .icon(Icon::Undo2)
            .visible_with(|booking: &Booking| booking.deleted_at.is_some())
    }

    async fn authorize(user: &User, booking: &Booking) -> laravel::Result<Access> {
        Ok(BookingPolicy::restore(user, booking))
    }

    async fn handle(booking: &mut Booking, _user: &User, _input: ()) -> laravel::Result<ActionResult> {
        Booking::restore(booking.id).await?;

        Ok(ActionResult::success("Booking restored."))
    }
}

/// Brings the selected bookings back, each asking for its seats.
#[derive(Action)]
pub struct RestoreBookings;

impl BulkAction for RestoreBookings {
    type Model = Booking;
    type User = User;
    type Input = ();

    fn definition(definition: ActionDefinition<Booking>) -> ActionDefinition<Booking> {
        definition
            .label("Restore")
            .icon(Icon::Undo2)
            .deselect_records_after_completion()
    }

    async fn authorize(user: &User, booking: &Booking) -> laravel::Result<Access> {
        Ok(if booking.deleted_at.is_none() {
            Access::deny("It is not deleted.")
        } else {
            BookingPolicy::restore(user, booking)
        })
    }

    async fn handle(booking: &mut Booking, _user: &User, _input: &()) -> laravel::Result<()> {
        Booking::restore(booking.id).await.map(|_| ())
    }
}
