use std::collections::{BTreeMap, BTreeSet, HashMap};

use laravel::auth::{Access, policy};
use laravel::db::{self, Builder};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::Enum;
use laravel::time::{Dates, Timestamp};
use laravel::validation::InvalidInput;
use serde::{Deserialize, Serialize};

use crate::models::{Action, Area, Money, Package, PackagePrice, Role, Setting, User, card, screen_of};

/// The most guests one booking holds.
pub const MAX_GUESTS: usize = 100;

/// A booking holds seats on one package for one or more guests. What it costs is the sum of its guests' prices, which
/// each guest keeps as it was when the booking was made.
#[model]
pub struct Booking {
    pub id: u64,
    pub package_id: u64,
    pub customer_id: Option<u64>,
    pub made_by_id: u64,
    pub contact_name: String,
    pub contact_phone: String,
    pub notes: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    #[belongs_to]
    pub package: BelongsTo<Package>,
    #[belongs_to(foreign_key = "customer_id")]
    pub customer: BelongsTo<Option<User>>,
    #[belongs_to(foreign_key = "made_by_id")]
    pub made_by: BelongsTo<User>,
    #[has_many]
    pub guests: HasMany<BookingGuest>,
    /// The payments that were not deleted.
    #[has_many(filter = Payment::deleted_at.is_null())]
    pub payments: HasMany<Payment>,
}

/// Where a booking stands, worked out from its guests and payments and never stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BookingState {
    Unpaid,
    DepositPaid,
    Paid,
}

impl BookingState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unpaid => "Unpaid",
            Self::DepositPaid => "Deposit paid",
            Self::Paid => "Paid",
        }
    }
}

impl Booking {
    /// The booking's one invoice number, from its id: `INV-000012`.
    pub fn number(&self) -> String {
        format!("INV-{:06}", self.id)
    }

    /// The booking whose invoice number, or bare number, is `text`.
    pub fn id_of_number(text: &str) -> Option<u64> {
        let text = text.trim();
        let digits = match text.get(..4) {
            Some(prefix) if prefix.eq_ignore_ascii_case("INV-") => &text[4..],
            _ => text,
        };

        match digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            true => None,
            false => digits.parse().ok(),
        }
    }

    /// What the guests cost together, which must be loaded. The sum fits, for the booking was refused otherwise.
    pub fn total(&self) -> Money {
        Money::sum(self.guests.iter().map(|guest| Money::from_sen(guest.price_sen)))
            .unwrap_or(Money::from_sen(u32::MAX))
    }

    /// What has been paid, over the payments that were not deleted, which must be loaded.
    pub fn paid(&self) -> Money {
        Money::sum(self.payments.iter().map(|payment| Money::from_sen(payment.amount_sen)))
            .unwrap_or(Money::from_sen(u32::MAX))
    }

    /// What is still to pay: the total less what was paid, and never below zero.
    pub fn balance(&self) -> Money {
        self.total().minus(self.paid())
    }

    pub fn state(&self) -> BookingState {
        if self.paid().sen() == 0 {
            BookingState::Unpaid
        } else if self.balance().sen() == 0 {
            BookingState::Paid
        } else {
            BookingState::DepositPaid
        }
    }

    /// The bookings `user` reaches. Whoever sees every booking sees all of them, the deleted ones too; a customer sees
    /// their own and no other, by list, page, search, filter, dashboard, invoice and receipt alike. It is the one
    /// query for "their own".
    pub fn reachable_by(query: Builder<Booking>, user: Option<&User>) -> Builder<Booking> {
        match user {
            Some(user) if user.may(Area::Bookings, Action::SeeHidden) => query,
            Some(user) if user.may(Area::Bookings, Action::List) => {
                query.filter(Booking::customer_id.eq(user.id) & Booking::deleted_at.is_null())
            }
            _ => query.filter(Booking::id.eq(0_u64)),
        }
    }

    /// The seats taken of each of `price_ids`: its guests in bookings that were not deleted. Counted, never stored. A
    /// locking read sees the latest of what others committed.
    async fn seats_taken(price_ids: &[u64], lock: bool) -> laravel::Result<HashMap<u64, u32>> {
        let guests = BookingGuest::query().filter(BookingGuest::package_price_id.is_in(price_ids.to_vec()));
        let guests = if lock { guests.lock_for_update() } else { guests };
        let guests = guests.get().await?;

        let booking_ids: Vec<u64> = guests
            .iter()
            .map(|guest| guest.booking_id)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let bookings = Booking::query().filter(Booking::id.is_in(booking_ids) & Booking::deleted_at.is_null());
        let bookings = if lock { bookings.lock_for_update() } else { bookings };
        let live: BTreeSet<u64> = bookings.pluck(Booking::id).await?.into_iter().collect();

        let mut taken: HashMap<u64, u32> = HashMap::new();
        for guest in guests.iter().filter(|guest| live.contains(&guest.booking_id)) {
            *taken.entry(guest.package_price_id).or_default() += 1;
        }

        Ok(taken)
    }

    /// The seats taken of each price, read under a lock, for a write that must not undercut them.
    pub async fn seats_taken_locked(price_ids: Vec<u64>) -> laravel::Result<HashMap<u64, u32>> {
        Self::seats_taken(&price_ids, true).await
    }

    /// The seats taken of each price, by price id, for a page that shows what is left.
    pub async fn seats_taken_of(price_ids: Vec<u64>) -> laravel::Result<HashMap<u64, u32>> {
        Self::seats_taken(&price_ids, false).await
    }

    /// Makes a booking: the one place that does. The prices it uses are locked first, so that two people can't take the
    /// last seat, and each guest's amount is read from the locked row: what the browser sent about money is never
    /// looked at. A customer's booking is always their own, and whoever makes it is `made_by`.
    pub async fn make(actor: &User, new: NewBooking) -> laravel::Result<Booking> {
        if !actor.may(Area::Bookings, Action::Create) {
            return Err(laravel::abort(403));
        }
        let new = new.checked()?;
        let is_customer = actor.role == Some(Role::Customer);
        let customer_id = if is_customer { Some(actor.id) } else { new.customer_id };
        let ids: Vec<u64> = new
            .guests
            .iter()
            .map(|guest| guest.package_price_id)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();

        db::transaction(async |_| {
            // The departure is locked before its prices, in the order that a save of the package takes them.
            let open = Package::open()
                .filter(Package::id.eq(new.package_id))
                .lock_for_update()
                .first()
                .await?;
            if open.is_none() {
                return Err(invalid("package_id", "Choose a departure that is open for booking."));
            }
            let prices = PackagePrice::query()
                .filter(PackagePrice::id.is_in(ids.clone()))
                .order_by(PackagePrice::id)
                .lock_for_update()
                .get()
                .await?;
            let prices: BTreeMap<u64, PackagePrice> = prices.into_iter().map(|price| (price.id, price)).collect();

            if let Some(customer_id) = customer_id.filter(|_| !is_customer) {
                let customer = User::query()
                    .filter(User::id.eq(customer_id) & User::deleted_at.is_null() & User::role.eq(Role::Customer))
                    .exists()
                    .await?;
                if !customer {
                    return Err(invalid(
                        "customer_id",
                        "Choose one of the customers, or leave it empty.",
                    ));
                }
            }
            for guest in &new.guests {
                match prices.get(&guest.package_price_id) {
                    Some(price)
                        if price.package_id == new.package_id && price.is_active && price.deleted_at.is_none() => {}
                    _ => return Err(invalid("guests", "Choose a price of this departure for each guest.")),
                }
            }

            let taken = Self::seats_taken(&ids, true).await?;
            let mut wanted: HashMap<u64, u32> = HashMap::new();
            for guest in &new.guests {
                *wanted.entry(guest.package_price_id).or_default() += 1;
            }
            for (id, wanted) in &wanted {
                let price = &prices[id];
                let left = price.seats.saturating_sub(taken.get(id).copied().unwrap_or(0));
                if *wanted > left {
                    return Err(invalid(
                        "guests",
                        match left {
                            0 => format!("{} is sold out.", price.name),
                            1 => format!("Only 1 seat is left for {}.", price.name),
                            left => format!("Only {left} seats are left for {}.", price.name),
                        },
                    ));
                }
            }

            let total = Money::sum(
                new.guests
                    .iter()
                    .map(|guest| Money::from_sen(prices[&guest.package_price_id].price_sen)),
            );
            if total.is_none() {
                return Err(invalid("guests", "This booking costs more than the app can add up."));
            }

            let booking = create!(Booking {
                package_id: new.package_id,
                customer_id,
                made_by_id: actor.id,
                contact_name: new.contact_name.clone(),
                contact_phone: new.contact_phone.clone(),
                notes: new.notes.clone(),
            })
            .await?;
            for guest in &new.guests {
                create!(BookingGuest {
                    booking_id: booking.id,
                    package_price_id: guest.package_price_id,
                    name: guest.name.clone(),
                    price_sen: prices[&guest.package_price_id].price_sen,
                })
                .await?;
            }

            Ok::<_, laravel::Error>(booking)
        })
        .await
    }

    /// Takes the booking back out of the trash, which asks for its seats again: the prices are locked first, and the
    /// seats must still be free.
    pub async fn restore(id: u64) -> laravel::Result<Booking> {
        db::transaction(async |_| {
            let guests = BookingGuest::query()
                .filter(BookingGuest::booking_id.eq(id))
                .get()
                .await?;
            let ids: Vec<u64> = guests
                .iter()
                .map(|guest| guest.package_price_id)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let prices = PackagePrice::query()
                .filter(PackagePrice::id.is_in(ids.clone()))
                .order_by(PackagePrice::id)
                .lock_for_update()
                .get()
                .await?;
            let mut booking = Booking::query()
                .filter(Booking::id.eq(id))
                .lock_for_update()
                .first()
                .await?
                .ok_or_else(|| laravel::abort(404))?;
            if booking.deleted_at.is_none() {
                return Ok(booking);
            }

            let taken = Self::seats_taken(&ids, true).await?;
            for price in &prices {
                let wanted = guests.iter().filter(|guest| guest.package_price_id == price.id).count() as u32;
                let left = price.seats.saturating_sub(taken.get(&price.id).copied().unwrap_or(0));
                if wanted > left {
                    return Err(laravel::abort_with(
                        409,
                        format!(
                            "The seats of {} are taken, so this booking can't come back.",
                            price.name
                        ),
                    ));
                }
            }

            booking.update().deleted_at(None::<Timestamp>).await?;

            Ok::<_, laravel::Error>(booking)
        })
        .await
    }

    /// Whether the package has a booking, deleted or not, which keeps it. The package is locked, so a booking made at the
    /// same moment waits. The panel runs its actions in a transaction, where a plain read may miss what was committed
    /// since it began, so this and the checks like it read under a lock.
    pub async fn hold_package(package_id: u64) -> laravel::Result<bool> {
        Package::query()
            .filter(Package::id.eq(package_id))
            .lock_for_update()
            .first()
            .await?;

        Ok(Booking::query()
            .filter(Booking::package_id.eq(package_id))
            .lock_for_update()
            .first()
            .await?
            .is_some())
    }

    /// Deletes the booking, unless it has payments. The booking is locked while its payments are counted, so a payment
    /// recorded at the same moment can't slip past.
    pub async fn remove(id: u64) -> laravel::Result<()> {
        db::transaction(async |_| {
            let mut booking = Booking::query()
                .filter(Booking::id.eq(id))
                .lock_for_update()
                .first()
                .await?
                .ok_or_else(|| laravel::abort(404))?;
            if Payment::query()
                .filter(Payment::booking_id.eq(id) & Payment::deleted_at.is_null())
                .lock_for_update()
                .first()
                .await?
                .is_some()
            {
                return Err(laravel::abort_with(
                    409,
                    "This booking has payments, so it can't be deleted. Delete its payments first.",
                ));
            }
            booking.update().deleted_at(laravel::now()).await?;

            Ok::<_, laravel::Error>(())
        })
        .await
    }
}

/// An error that the form shows beside `field`.
pub fn invalid(field: &str, message: impl Into<String>) -> laravel::Error {
    let mut errors = InvalidInput::new();
    errors.add(field, message.into());

    errors.into()
}

/// What a booking is made from: the departure, the contact and the guests, each with the price they chose. There is
/// no amount in it. The server reads every amount from the database.
#[derive(Clone, Debug)]
pub struct NewBooking {
    pub package_id: u64,
    pub customer_id: Option<u64>,
    pub contact_name: String,
    pub contact_phone: String,
    pub notes: Option<String>,
    pub guests: Vec<NewGuest>,
}

#[derive(Clone, Debug)]
pub struct NewGuest {
    pub package_price_id: u64,
    pub name: String,
}

impl NewBooking {
    /// The booking with its text trimmed, or the first thing wrong with it, which needs no database to see.
    pub fn checked(mut self) -> laravel::Result<Self> {
        self.contact_name = self.contact_name.trim().to_string();
        self.contact_phone = self.contact_phone.trim().to_string();
        self.notes = self
            .notes
            .map(|notes| notes.trim().to_string())
            .filter(|notes| !notes.is_empty());
        check_text("contact_name", &self.contact_name, 255)?;
        check_text("contact_phone", &self.contact_phone, 30)?;
        check_phone(&self.contact_phone)?;
        if let Some(notes) = &self.notes {
            check_text("notes", notes, 5000)?;
        }

        if self.guests.is_empty() {
            return Err(invalid("guests", "Add at least one guest."));
        }
        if self.guests.len() > MAX_GUESTS {
            return Err(invalid(
                "guests",
                format!("A booking holds at most {MAX_GUESTS} guests."),
            ));
        }
        for guest in &mut self.guests {
            guest.name = guest.name.trim().to_string();
            check_text("guests", &guest.name, 255)?;
        }

        Ok(self)
    }
}

/// A text of a booking: given, not too long, and not a card number, which is never kept.
pub fn check_text(field: &str, value: &str, max: usize) -> laravel::Result<()> {
    if value.is_empty() {
        Err(invalid(field, "This is required."))
    } else if value.chars().count() > max {
        Err(invalid(field, format!("Use at most {max} characters.")))
    } else if card::looks_like_a_number(value) {
        Err(invalid(field, "Don't enter a card number here."))
    } else {
        Ok(())
    }
}

/// A phone number: digits with `+`, spaces, dashes and brackets, and at least 6 digits.
pub fn check_phone(text: &str) -> laravel::Result<()> {
    let fits = text
        .chars()
        .all(|character| character.is_ascii_digit() || matches!(character, '+' | ' ' | '-' | '(' | ')'))
        && text.chars().filter(char::is_ascii_digit).count() >= 6;

    if fits {
        Ok(())
    } else {
        Err(invalid(
            "contact_phone",
            "Enter a phone number such as +60 12-345 6789.",
        ))
    }
}

/// One guest of a booking and the price they were given, in whole sen, when it was made.
#[model]
pub struct BookingGuest {
    pub id: u64,
    pub booking_id: u64,
    pub package_price_id: u64,
    pub name: String,
    pub price_sen: u32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub booking: BelongsTo<Booking>,
    #[belongs_to]
    pub package_price: BelongsTo<PackagePrice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum, halogen::HasLabel, halogen::HasOptions)]
#[serde(rename_all = "snake_case")]
pub enum PaymentKind {
    Full,
    Deposit,
    Balance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum, halogen::HasLabel, halogen::HasOptions)]
#[serde(rename_all = "snake_case")]
pub enum PaymentMethod {
    Cash,
    Card,
}

/// Money the agency has already received. The app never takes money itself, and a payment is never edited.
#[model]
pub struct Payment {
    pub id: u64,
    pub booking_id: u64,
    pub recorded_by_id: u64,
    pub kind: PaymentKind,
    pub method: PaymentMethod,
    pub amount_sen: u32,
    /// The last four digits of the card, when it was paid by card and they were given. Never more.
    pub card_last_four: Option<String>,
    pub paid_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    #[belongs_to]
    pub booking: BelongsTo<Booking>,
    #[belongs_to(foreign_key = "recorded_by_id")]
    pub recorded_by: BelongsTo<User>,
}

/// What a person asks to record: the kind, how it was paid and when. The amount is not in it, for the server works it
/// out from the kind. What it prints leaves the card out, since the text of a request that was refused may be a whole
/// card number.
#[derive(Clone)]
pub struct NewPayment {
    pub kind: PaymentKind,
    pub method: PaymentMethod,
    pub card_last_four: Option<String>,
    pub paid_at: Option<Timestamp>,
}

impl std::fmt::Debug for NewPayment {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("NewPayment")
            .field("kind", &self.kind)
            .field("method", &self.method)
            .field("card_last_four", &self.card_last_four.as_ref().map(|_| "[left out]"))
            .field("paid_at", &self.paid_at)
            .finish()
    }
}

impl Payment {
    /// The payment's one receipt number, from its id: `RE-000034`.
    pub fn number(&self) -> String {
        format!("RE-{:06}", self.id)
    }

    /// The payments `user` reaches: those of the bookings they reach, and no deleted payment for a customer.
    pub fn reachable_by(query: Builder<Payment>, user: Option<&User>) -> Builder<Payment> {
        match user {
            Some(user) if user.may(Area::Bookings, Action::SeeHidden) => query,
            Some(user) if user.may(Area::Payments, Action::View) => {
                query.filter(Payment::deleted_at.is_null()).has_where(
                    Payment::booking,
                    Booking::customer_id.eq(user.id) & Booking::deleted_at.is_null(),
                )
            }
            _ => query.filter(Payment::id.eq(0_u64)),
        }
    }

    /// The kinds that apply to a booking now, in the order a form offers them: a full payment or a deposit before
    /// anything is paid, and the balance after a deposit while some is left. Loaded guests and payments needed.
    pub fn kinds_for(booking: &Booking) -> Vec<PaymentKind> {
        if booking.total().sen() == 0 || booking.deleted_at.is_some() {
            Vec::new()
        } else if booking.payments.is_empty() {
            vec![PaymentKind::Full, PaymentKind::Deposit]
        } else if booking.balance().sen() > 0 && booking.payments.iter().any(|p| p.kind == PaymentKind::Deposit) {
            vec![PaymentKind::Balance]
        } else {
            Vec::new()
        }
    }

    /// Records a payment: the one place that does. The booking is locked while it is, and what was already paid is read
    /// under the lock, so a double click can't pay twice. The amount comes from the kind: full is the whole total,
    /// deposit is the deposit per guest times the guests and at most the total, balance is what is left.
    pub async fn record(actor: &User, booking_id: u64, new: NewPayment) -> laravel::Result<Payment> {
        if !actor.may(Area::Payments, Action::Create) {
            return Err(laravel::abort(403));
        }
        let given = new
            .card_last_four
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty());
        let card_last_four = match (new.method, given) {
            (PaymentMethod::Cash, Some(_)) => {
                return Err(invalid("card_last_four", "Leave the card empty for a cash payment."));
            }
            (PaymentMethod::Cash, None) => None,
            (PaymentMethod::Card, given) => given
                .map(card::last_four)
                .transpose()
                .map_err(|message| invalid("card_last_four", message))?
                .flatten(),
        };
        let paid_at = new.paid_at.unwrap_or_else(|| laravel::now().timestamp());
        if paid_at.is_future() {
            return Err(invalid("paid_at", "A payment can't be dated in the future."));
        }

        db::transaction(async |_| {
            let booking = Booking::query()
                .filter(Booking::id.eq(booking_id))
                .lock_for_update()
                .first()
                .await?
                .ok_or_else(|| laravel::abort(404))?;
            if booking.deleted_at.is_some() {
                return Err(invalid("kind", "This booking is deleted, so it takes no payment."));
            }

            let guests = BookingGuest::query()
                .filter(BookingGuest::booking_id.eq(booking_id))
                .lock_for_update()
                .get()
                .await?;
            let payments = Payment::query()
                .filter(Payment::booking_id.eq(booking_id) & Payment::deleted_at.is_null())
                .lock_for_update()
                .get()
                .await?;
            let total = Money::sum(guests.iter().map(|guest| Money::from_sen(guest.price_sen)))
                .ok_or_else(|| invalid("kind", "This booking costs more than the app can add up."))?;
            let paid = Money::sum(payments.iter().map(|payment| Money::from_sen(payment.amount_sen)))
                .ok_or_else(|| invalid("kind", "This booking has more paid than the app can add up."))?;

            let amount = match new.kind {
                PaymentKind::Full | PaymentKind::Deposit if !payments.is_empty() => {
                    return Err(invalid(
                        "kind",
                        "A payment was recorded already. Only the balance is left to record.",
                    ));
                }
                PaymentKind::Full => total,
                PaymentKind::Deposit => {
                    let per_guest = Money::from_sen(Setting::current().await?.deposit_per_guest_sen);
                    let deposit = per_guest.times(guests.len() as u32).unwrap_or(total);

                    deposit.min(total)
                }
                PaymentKind::Balance => {
                    if !payments.iter().any(|payment| payment.kind == PaymentKind::Deposit) {
                        return Err(invalid("kind", "The balance follows a deposit, and none was recorded."));
                    }

                    total.minus(paid)
                }
            };
            if amount.sen() == 0 {
                return Err(invalid("kind", "Nothing is left to pay on this booking."));
            }

            let payment = create!(Payment {
                booking_id,
                recorded_by_id: actor.id,
                kind: new.kind,
                method: new.method,
                amount_sen: amount.sen(),
                card_last_four: card_last_four.clone(),
                paid_at,
            })
            .await?;

            Ok::<_, laravel::Error>(payment)
        })
        .await
    }

    /// Deletes a wrong payment, latest first: the booking is locked, and only its latest payment goes.
    pub async fn remove(id: u64) -> laravel::Result<()> {
        db::transaction(async |_| {
            let found = Payment::query()
                .filter(Payment::id.eq(id))
                .first()
                .await?
                .ok_or_else(|| laravel::abort(404))?;
            Booking::query()
                .filter(Booking::id.eq(found.booking_id))
                .lock_for_update()
                .first()
                .await?;
            let mut payment = Payment::query()
                .filter(Payment::id.eq(id) & Payment::deleted_at.is_null())
                .lock_for_update()
                .first()
                .await?
                .ok_or_else(|| laravel::abort(404))?;
            let later = Payment::query()
                .filter(
                    Payment::booking_id.eq(payment.booking_id)
                        & Payment::deleted_at.is_null()
                        & Payment::id.gt(payment.id),
                )
                .lock_for_update()
                .first()
                .await?;
            if later.is_some() {
                return Err(laravel::abort_with(
                    409,
                    "A later payment was recorded. Delete the latest payment first.",
                ));
            }
            payment.update().deleted_at(laravel::now()).await?;

            Ok::<_, laravel::Error>(())
        })
        .await
    }
}

/// Who may do what with the bookings comes from the permission table. Without `AGENCY_FEATURES` the screens do not
/// exist. A customer reaches their own booking and no other: the page of someone else's is a 404 however they ask.
pub struct BookingPolicy;

#[policy]
impl BookingPolicy {
    /// The history of a record is read by those who read the log, whatever they may do with the record.
    pub fn view_activity(user: &User, _record: &Booking) -> bool {
        user.may(Area::Activity, Action::View)
    }

    pub fn view_any(user: &User) -> Access {
        screen_of(user, Area::Bookings, Action::List, "bookings")
    }

    pub fn view(user: &User, booking: &Booking) -> Access {
        owned(user, booking, Action::View)
    }

    pub fn create(user: &User) -> Access {
        screen_of(user, Area::Bookings, Action::Create, "bookings")
    }

    pub fn update(user: &User, booking: &Booking) -> Access {
        owned(user, booking, Action::Update)
    }

    pub fn delete(user: &User, booking: &Booking) -> Access {
        owned(user, booking, Action::Delete)
    }

    pub fn restore(user: &User, booking: &Booking) -> Access {
        owned(user, booking, Action::Restore)
    }

    pub fn force_delete(_user: &User, _booking: &Booking) -> Access {
        Access::deny("Bookings stay in the trash so they can be restored.")
    }
}

fn owned(user: &User, booking: &Booking, action: Action) -> Access {
    let access = screen_of(user, Area::Bookings, action, "bookings");
    if access.allowed()
        && !user.may(Area::Bookings, Action::SeeHidden)
        && (booking.customer_id != Some(user.id) || booking.deleted_at.is_some())
    {
        return Access::deny_as_not_found();
    }

    access
}

impl BookingGuest {
    /// Whether a guest, of a booking deleted or not, has this price, which then can't be removed. The price is locked,
    /// so a booking made at the same moment waits.
    pub async fn hold_price(price_id: u64) -> laravel::Result<bool> {
        PackagePrice::query()
            .filter(PackagePrice::id.eq(price_id))
            .lock_for_update()
            .first()
            .await?;

        Ok(BookingGuest::query()
            .filter(BookingGuest::package_price_id.eq(price_id))
            .lock_for_update()
            .first()
            .await?
            .is_some())
    }

    /// The guests of the bookings `user` reaches, by the same rule as the bookings.
    pub fn reachable_by(query: Builder<BookingGuest>, user: Option<&User>) -> Builder<BookingGuest> {
        match user {
            Some(user) if user.may(Area::Bookings, Action::SeeHidden) => query,
            Some(user) if user.may(Area::Bookings, Action::List) => query.has_where(
                BookingGuest::booking,
                Booking::customer_id.eq(user.id) & Booking::deleted_at.is_null(),
            ),
            _ => query.filter(BookingGuest::id.eq(0_u64)),
        }
    }
}

/// The names of a booking's guests are corrected on the booking, by whoever may update it. No guest is added or
/// removed: to change who comes or what they pay, delete the booking and make a new one.
pub struct BookingGuestPolicy;

#[policy]
impl BookingGuestPolicy {
    /// The history of a record is read by those who read the log, whatever they may do with the record.
    pub fn view_activity(user: &User, _record: &BookingGuest) -> bool {
        user.may(Area::Activity, Action::View)
    }

    pub fn view_any(user: &User) -> Access {
        screen_of(user, Area::Bookings, Action::List, "guests")
    }

    pub fn view(user: &User, _guest: &BookingGuest) -> Access {
        screen_of(user, Area::Bookings, Action::View, "guests")
    }

    pub fn create(_user: &User) -> Access {
        Access::deny("To add a guest, delete the booking and make a new one.")
    }

    pub fn update(user: &User, _guest: &BookingGuest) -> Access {
        screen_of(user, Area::Bookings, Action::Update, "guests")
    }

    pub fn delete(_user: &User, _guest: &BookingGuest) -> Access {
        Access::deny("To remove a guest, delete the booking and make a new one.")
    }
}

/// The payments of a booking are made, shown and deleted from the booking's page. No payment is edited.
pub struct PaymentPolicy;

#[policy]
impl PaymentPolicy {
    pub fn view_any(user: &User) -> Access {
        screen_of(user, Area::Payments, Action::List, "payments")
    }

    pub fn view(user: &User, _payment: &Payment) -> Access {
        screen_of(user, Area::Payments, Action::View, "payments")
    }

    pub fn create(user: &User) -> Access {
        screen_of(user, Area::Payments, Action::Create, "payments")
    }

    pub fn update(_user: &User, _payment: &Payment) -> Access {
        Access::deny("A payment can't be edited. Delete it and record it again.")
    }

    pub fn delete(user: &User, _payment: &Payment) -> Access {
        screen_of(user, Area::Payments, Action::Delete, "payments")
    }

    pub fn restore(_user: &User, _payment: &Payment) -> Access {
        Access::deny("A deleted payment stays deleted.")
    }

    pub fn force_delete(_user: &User, _payment: &Payment) -> Access {
        Access::deny("Payments stay in the trash.")
    }
}

#[factory(Booking)]
pub struct BookingFactory;

impl BookingFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Booking> {
        create!(Booking {
            package: Package::factory(),
            made_by: User::factory(),
            contact_name: fake.name(),
            contact_phone: "+60 12-555 0100",
        })
    }

    pub fn deleted(self) -> Self {
        self.state(|booking, _| booking.deleted_at(laravel::now()))
    }
}

#[factory(BookingGuest)]
pub struct BookingGuestFactory;

impl BookingGuestFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<BookingGuest> {
        create!(BookingGuest {
            booking: Booking::factory(),
            package_price: PackagePrice::factory(),
            name: fake.name(),
            price_sen: 100_000,
        })
    }
}

#[factory(Payment)]
pub struct PaymentFactory;

impl PaymentFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<Payment> {
        create!(Payment {
            booking: Booking::factory(),
            recorded_by: User::factory(),
            kind: PaymentKind::Full,
            method: PaymentMethod::Cash,
            amount_sen: 100_000,
            paid_at: laravel::now(),
        })
    }

    pub fn deleted(self) -> Self {
        self.state(|payment, _| payment.deleted_at(laravel::now()))
    }
}
