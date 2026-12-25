use halogen::action::{
    ActionGroup, Actions, BulkActions, DeleteAction, DeleteBulkAction, EditAction, UrlAction, ViewAction,
};
use halogen::entries::{Infolist, RepeatableEntry, TableColumn, TextEntry};
use halogen::form::{
    Callout, DatePicker, Form, FormData, Hidden, Operation, Repeater, Section, Select, TextInput, Textarea, field,
};
use halogen::table::{QueryFilter, SelectFilter, SortDirection, Table, TextColumn, TrashedFilter};
use halogen::{HasLabel, Icon, Input, Status};
use laravel::context;
use laravel::db::{self, Builder, Json};
use laravel::model::Relation;
use laravel::time::civil;
use laravel::validation::{Field, Rule, RuleError, ValidationRule};
use serde::{Deserialize, Serialize};

use crate::admin::booking_actions::{
    DeleteLatestPayment, RecordBalance, RecordDeposit, RecordFull, RestoreBooking, RestoreBookings,
};
use crate::models::{
    Action, Area, Booking, BookingGuest, BookingGuestPolicy, BookingPolicy, Money, NewBooking, NewGuest, Package,
    PackagePrice, Payment, Role, Tour, User, card,
};

/// A text of a booking is never a card number. The message does not say what was typed.
pub struct NoCardNumber;

impl ValidationRule for NoCardNumber {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        match field.value.and_then(|value| value.as_str()) {
            Some(text) if card::looks_like_a_number(text) => Err(RuleError::invalid("Don't enter a card number here.")),
            _ => Ok(()),
        }
    }
}

/// A phone number is digits, `+`, spaces, dashes and brackets.
struct IsAPhoneNumber;

impl ValidationRule for IsAPhoneNumber {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        match field.value.and_then(|value| value.as_str()) {
            Some(text) if crate::models::check_phone(text.trim()).is_err() => {
                Err(RuleError::invalid("Enter a phone number such as +60 12-345 6789."))
            }
            _ => Ok(()),
        }
    }
}

/// How a departure reads in a list of choices: "7 Feb 2027, Bali Heritage".
fn departure_label(package: &Package) -> String {
    format!("{}, {}", package.departs_on.strftime("%-d %b %Y"), package.tour.name)
}

/// The open departures whose date or tour holds `search`.
async fn departures_matching(search: String) -> laravel::Result<Vec<(u64, String)>> {
    let search = search.to_lowercase();
    let packages = Package::open().with(Package::tour).limit(300).get().await?;

    Ok(packages
        .iter()
        .map(|package| (package.id, departure_label(package)))
        .filter(|(_, label)| label.to_lowercase().contains(&search))
        .take(100)
        .collect())
}

/// The label of an open departure, and nothing for any other: a booking can't choose one.
async fn open_departure_label(id: u64) -> laravel::Result<Option<String>> {
    let package = Package::open()
        .filter(Package::id.eq(id))
        .with(Package::tour)
        .first()
        .await?;

    Ok(package.as_ref().map(departure_label))
}

/// How a price reads: "Adult twin share RM 2,180 (3 left), 7 Feb 2027, Bali Heritage". What tells the prices of one
/// departure apart comes first, since a narrow box cuts the end off.
fn price_label(price: &PackagePrice, package: &Package, left: u32) -> String {
    format!(
        "{} {} ({left} left), {}",
        price.name,
        Money::from_sen(price.price_sen),
        departure_label(package)
    )
}

/// The active prices of the open departures that still have a seat, whose label holds `search`.
async fn prices_matching(search: String) -> laravel::Result<Vec<(u64, String)>> {
    let search = search.to_lowercase();
    let packages = Package::open()
        .with((Package::tour, Package::live_prices))
        .limit(300)
        .get()
        .await?;
    let ids: Vec<u64> = packages
        .iter()
        .flat_map(|package| package.live_prices.iter().map(|price| price.id))
        .collect();
    let taken = Booking::seats_taken_of(ids).await?;

    let mut found = Vec::new();
    for package in &packages {
        for price in package.live_prices.iter().filter(|price| price.is_active) {
            let left = price.seats.saturating_sub(taken.get(&price.id).copied().unwrap_or(0));
            let label = price_label(price, package, left);
            if left > 0 && label.to_lowercase().contains(&search) {
                found.push((price.id, label));
            }
        }
    }
    found.truncate(100);

    Ok(found)
}

/// The label of an active price of an open departure, and nothing for any other.
async fn open_price_label(id: u64) -> laravel::Result<Option<String>> {
    let Some(price) = PackagePrice::query()
        .filter(PackagePrice::id.eq(id) & PackagePrice::is_active.eq(true) & PackagePrice::deleted_at.is_null())
        .first()
        .await?
    else {
        return Ok(None);
    };
    let package = Package::open()
        .filter(Package::id.eq(price.package_id))
        .with(Package::tour)
        .first()
        .await?;
    let Some(package) = package else { return Ok(None) };
    let taken = Booking::seats_taken_of(vec![price.id]).await?;
    let left = price.seats.saturating_sub(taken.get(&price.id).copied().unwrap_or(0));

    Ok(Some(price_label(&price, &package, left)))
}

/// The customers a staff member may pick for a booking, whose name or email holds `search`.
async fn customers_matching(search: String) -> laravel::Result<Vec<(u64, String)>> {
    let customers = User::query()
        .filter(
            User::role.eq(Role::Customer)
                & User::deleted_at.is_null()
                & (User::name.contains(search.as_str()) | User::email.contains(search.as_str())),
        )
        .order_by(User::name)
        .limit(50)
        .get()
        .await?;

    Ok(customers
        .into_iter()
        .map(|user| (user.id, format!("{} ({})", user.name, user.email)))
        .collect())
}

async fn customer_label(id: u64) -> laravel::Result<Option<String>> {
    Ok(User::query()
        .filter(User::id.eq(id) & User::role.eq(Role::Customer) & User::deleted_at.is_null())
        .first()
        .await?
        .map(|user| format!("{} ({})", user.name, user.email)))
}

/// Whether the user picks the customer of a booking: a customer's own booking is always their own.
fn picks_customers(user: &User) -> bool {
    user.may(Area::Bookings, Action::SeeHidden)
}

/// One guest as the create form asks for it: a name and the price they choose. No amount: it comes from the database.
#[derive(Input, Serialize, Deserialize, Clone)]
pub struct GuestInput {
    pub name: String,
    pub package_price_id: u64,
}

/// What the create form asks besides the booking's own columns: the guests.
#[derive(Input, Serialize, Deserialize, Default)]
pub struct BookingInput {
    /// Whether the site is the demo, which the form says in a notice. Never stored.
    #[serde(default)]
    pub demo: bool,
    #[serde(default)]
    pub guests: Option<Json<Vec<GuestInput>>>,
}

/// The money of each booking in a list or a page, from what is loaded.
fn money(amount: Money) -> String {
    amount.to_string()
}

/// The first line of a booking's tour and date, from what is loaded.
fn tour_of(booking: &Booking) -> String {
    booking.package.tour.name.clone()
}

/// What a booking's guests cost together, and what was paid on it, as SQL on the `bookings` table: one way for the list,
/// the filter and the dashboard to ask.
macro_rules! total {
    () => {
        "(SELECT COALESCE(SUM(g.price_sen), 0) FROM booking_guests g WHERE g.booking_id = bookings.id)"
    };
}

macro_rules! paid {
    () => {
        "(SELECT COALESCE(SUM(p.amount_sen), 0) FROM payments p WHERE p.booking_id = bookings.id AND p.deleted_at IS NULL)"
    };
}

/// The bookings in the state `state`, in the one way the list, the filter and the dashboard ask for it. Any other word
/// asks for the bookings with a balance to pay.
pub fn in_state(query: Builder<Booking>, state: &str) -> Builder<Booking> {
    let condition: db::Condition = match state {
        "unpaid" => db::raw!(concat!(paid!(), " = 0")).into(),
        "deposit_paid" => db::raw!(concat!(paid!(), " > 0 AND ", paid!(), " < ", total!())).into(),
        "paid" => db::raw!(concat!(paid!(), " > 0 AND ", paid!(), " >= ", total!())).into(),
        _ => db::raw!(concat!(total!(), " > ", paid!())).into(),
    };

    query.filter(condition)
}

/// A range of departure dates, as the filter asks for it.
#[derive(Input, Serialize, Deserialize, Default)]
pub struct DepartsBetween {
    pub from: Option<civil::Date>,
    pub until: Option<civil::Date>,
}

/// The tours whose name holds `search`.
async fn tours_matching(search: String) -> laravel::Result<Vec<(u64, String)>> {
    let tours = Tour::query()
        .filter(Tour::name.contains(search.as_str()))
        .order_by(Tour::name)
        .limit(50)
        .get()
        .await?;

    Ok(tours.into_iter().map(|tour| (tour.id, tour.name)).collect())
}

/// The tours of the ids that a filter holds, each with its name, and none for an id that is not a tour.
async fn tour_labels(ids: Vec<String>) -> laravel::Result<Vec<(u64, String)>> {
    let ids: Vec<u64> = ids.iter().filter_map(|id| id.parse().ok()).collect();
    let tours = Tour::query().filter(Tour::id.is_in(ids)).get().await?;

    Ok(tours.into_iter().map(|tour| (tour.id, tour.name)).collect())
}

/// What a booking's list looks for in the text: its number, its contact or one of its guests.
fn matching(query: Builder<Booking>, search: &str) -> Builder<Booking> {
    let by_number = Booking::id_of_number(search).map(|id| Booking::id.eq(id));
    let text = Booking::contact_name.contains(search)
        | Booking::contact_phone.contains(search)
        | Booking::guests.exists_where(BookingGuest::name.contains(search));

    query.filter(match by_number {
        Some(number) => text | number,
        None => text,
    })
}

/// The seats of a booking: who comes, and the booking itself, kept by the people their role allows.
#[halogen::resource(
    model = Booking,
    policy = BookingPolicy,
    input = BookingInput,
    navigation_icon = Icon::Ticket,
    record_title_attribute = Booking::contact_name,
    soft_deletes = Booking::deleted_at
)]
impl halogen::ResourceHooks for BookingResource {
    fn query(query: Builder<Booking>, user: Option<&User>, _: &()) -> Builder<Booking> {
        Booking::reachable_by(query, user).with((
            Booking::guests,
            Booking::payments,
            Booking::package.with(Package::tour),
        ))
    }

    fn form(form: Form<Booking>) -> Form<Booking> {
        form.components((
            // True in the demo alone: the default is read for each request, so the form needs no switch of its own.
            Hidden::new(BookingInput::demo).default_with(|_: &User| crate::config::Features::demo()),
            Callout::new("This is a demo")
                .description(
                    "Use made-up names and phone numbers. Never type a real person's details or a card number.",
                )
                .status(Status::Warning)
                .visible_when(field(BookingInput::demo).is_true()),
            Section::new("Departure").columns(2).schema((
                Select::new(Booking::package_id)
                    .label("Departure")
                    .required()
                    .search_results_with(departures_matching)
                    .option_label_with(open_departure_label)
                    .visible_on(Operation::Create),
                Select::new(Booking::customer_id)
                    .label("Customer")
                    .search_results_with(customers_matching)
                    .option_label_with(customer_label)
                    .visible_on(Operation::Create)
                    .visible_for(picks_customers),
            )),
            Section::new("Guests").schema((Repeater::new(BookingInput::guests)
                .label("Guests")
                .schema(|guest: Form<GuestInput>| {
                    guest.columns(2).components((
                        TextInput::new(GuestInput::name)
                            .required()
                            .max_length(255)
                            .rule(Rule::custom(NoCardNumber)),
                        Select::new(GuestInput::package_price_id)
                            .label("Price")
                            .required()
                            .search_results_with(prices_matching)
                            .option_label_with(open_price_label),
                    ))
                })
                .item_label(GuestInput::name)
                .min_items(1)
                .max_items(crate::models::MAX_GUESTS as u32)
                .default_items(1)
                .add_action_label("Add a guest")
                .visible_on(Operation::Create),)),
            Section::new("Contact").columns(2).schema((
                TextInput::new(Booking::contact_name)
                    .required()
                    .max_length(255)
                    .rule(Rule::custom(NoCardNumber)),
                TextInput::new(Booking::contact_phone)
                    .required()
                    .max_length(30)
                    .rule(Rule::custom(IsAPhoneNumber))
                    .rule(Rule::custom(NoCardNumber)),
                Textarea::new(Booking::notes)
                    .max_length(5000)
                    .rule(Rule::custom(NoCardNumber))
                    .column_span_full(),
            )),
        ))
    }

    /// The guests are not a column of the booking, so the form's input carries them to `create_record`.
    async fn mutate_before_create(
        _data: &mut FormData<Booking>,
        input: &BookingInput,
        _user: &User,
    ) -> laravel::Result<()> {
        let guests: Vec<GuestInput> = input.guests.as_ref().map(|guests| guests.0.clone()).unwrap_or_default();
        context::add("booking_guests", guests);

        Ok(())
    }

    /// A booking is made in one place, which reads every amount from the database. What the form says about the
    /// departure, the customer and the guests is only a choice: the server checks each, and takes no amount.
    async fn create_record(data: FormData<Booking>, user: &User) -> laravel::Result<Booking> {
        let guests: Vec<GuestInput> = context::get("booking_guests").unwrap_or_default();

        Booking::make(
            user,
            NewBooking {
                package_id: data.get(Booking::package_id).unwrap_or_default(),
                customer_id: data.get(Booking::customer_id).unwrap_or_default(),
                contact_name: data.get(Booking::contact_name).unwrap_or_default(),
                contact_phone: data.get(Booking::contact_phone).unwrap_or_default(),
                notes: data.get(Booking::notes).unwrap_or_default(),
                guests: guests
                    .into_iter()
                    .map(|guest| NewGuest {
                        package_price_id: guest.package_price_id,
                        name: guest.name,
                    })
                    .collect(),
            },
        )
        .await
    }

    /// After a booking is made, only its contact and notes are edited, here. The guests' names have their own table.
    /// Whatever else a request sends is left out.
    async fn save_record(mut record: Booking, data: FormData<Booking>, _user: &User) -> laravel::Result<Booking> {
        let name = data
            .get(Booking::contact_name)
            .unwrap_or_else(|| record.contact_name.clone());
        let phone = data
            .get(Booking::contact_phone)
            .unwrap_or_else(|| record.contact_phone.clone());
        let notes = data.get(Booking::notes).unwrap_or_else(|| record.notes.clone());
        record
            .update()
            .contact_name(name)
            .contact_phone(phone)
            .notes(notes)
            .await?;

        Ok(record)
    }

    /// A booking with payments stays, and the check runs under a lock on the booking.
    async fn delete_record(record: Booking, _user: &User) -> laravel::Result<()> {
        Booking::remove(record.id).await
    }

    fn infolist(infolist: Infolist<Booking>) -> Infolist<Booking> {
        infolist.components((
            Section::new("Booking").columns(3).schema((
                TextEntry::computed("number", |booking: &Booking| booking.number()).label("Number"),
                TextEntry::computed("tour", tour_of).label("Tour"),
                TextEntry::computed("departs", |booking: &Booking| {
                    booking.package.departs_on.strftime("%-d %b %Y").to_string()
                })
                .label("Departs"),
                TextEntry::new(Booking::contact_name),
                TextEntry::new(Booking::contact_phone),
                TextEntry::computed("state", |booking: &Booking| booking.state().label().to_string()).label("State"),
                TextEntry::new(Booking::notes)
                    .placeholder("No notes")
                    .column_span_full(),
            )),
            Section::new("Amounts").columns(3).schema((
                TextEntry::computed("total", |booking: &Booking| money(booking.total())).label("Total"),
                TextEntry::computed("paid", |booking: &Booking| money(booking.paid())).label("Paid"),
                TextEntry::computed("balance", |booking: &Booking| money(booking.balance())).label("Balance"),
            )),
            RepeatableEntry::relationship(Booking::guests)
                .label("Guests")
                .table(["Name", "Price"].map(TableColumn::new))
                .schema((
                    TextEntry::new(BookingGuest::name),
                    TextEntry::computed("price", |guest: &BookingGuest| {
                        Money::from_sen(guest.price_sen).to_string()
                    })
                    .label("Price"),
                ))
                .column_span_full(),
            RepeatableEntry::relationship(Booking::payments)
                .label("Payments")
                .table(["Receipt", "Kind", "Method", "Amount", "Card", "Paid"].map(TableColumn::new))
                .schema((
                    TextEntry::computed("receipt", |payment: &Payment| {
                        format!(
                            "<a href=\"/payments/{}/receipt.pdf\" target=\"_blank\" rel=\"noopener\">{}</a>",
                            payment.id,
                            payment.number()
                        )
                    })
                    .label("Receipt")
                    .html(),
                    TextEntry::computed("kind", |payment: &Payment| payment.kind.label().text()).label("Kind"),
                    TextEntry::computed("method", |payment: &Payment| payment.method.label().text()).label("Method"),
                    TextEntry::computed("amount", |payment: &Payment| {
                        Money::from_sen(payment.amount_sen).to_string()
                    })
                    .label("Amount"),
                    TextEntry::computed("card", |payment: &Payment| {
                        payment
                            .card_last_four
                            .as_ref()
                            .map(|digits| format!("ending {digits}"))
                            .unwrap_or_default()
                    })
                    .label("Card"),
                    TextEntry::new(Payment::paid_at).label("Paid").date_time(),
                ))
                .column_span_full(),
        ))
    }

    fn table(table: Table<Booking>) -> Table<Booking> {
        table
            .columns((
                TextColumn::computed("number", |booking: &Booking| booking.number()).label("Number"),
                TextColumn::computed("tour", tour_of).label("Tour"),
                TextColumn::computed("departs", |booking: &Booking| {
                    booking.package.departs_on.strftime("%-d %b %Y").to_string()
                })
                .label("Departure"),
                TextColumn::computed("contact", |booking: &Booking| booking.contact_name.clone()).label("Contact"),
                TextColumn::computed("guests", |booking: &Booking| booking.guests.len()).label("Guests"),
                TextColumn::computed("total", |booking: &Booking| money(booking.total())).label("Total"),
                TextColumn::computed("balance", |booking: &Booking| money(booking.balance())).label("Balance"),
                TextColumn::computed("state", |booking: &Booking| booking.state().label().to_string()).label("State"),
            ))
            .search_with(|query: Builder<Booking>, _user: &User, search: &str| matching(query, search))
            .default_sort(Booking::id, SortDirection::Desc)
            .filters((
                SelectFilter::query("tour")
                    .label("Tour")
                    .search_results_with(tours_matching)
                    .option_labels_with(tour_labels)
                    .query_with(|query: Builder<Booking>, _user: &User, tours: &[String]| {
                        let ids: Vec<u64> = tours.iter().filter_map(|id| id.parse().ok()).collect();
                        query.has_where(Booking::package, Package::tour_id.is_in(ids))
                    }),
                SelectFilter::query("state")
                    .label("State")
                    .options([("unpaid", "Unpaid"), ("deposit_paid", "Deposit paid"), ("paid", "Paid")])
                    .query_with(
                        |query: Builder<Booking>, _user: &User, states: &[String]| match states.first() {
                            Some(state) => in_state(query, state),
                            None => query,
                        },
                    ),
                QueryFilter::new("departs")
                    .label("Departs")
                    .schema(|form: Form<DepartsBetween>| {
                        form.columns(2).components((
                            DatePicker::new(DepartsBetween::from).label("From"),
                            DatePicker::new(DepartsBetween::until).label("Until"),
                        ))
                    })
                    .query_with(|query: Builder<Booking>, _user: &User, between: &DepartsBetween| {
                        let mut condition = Package::id.gt(0_u64);
                        if let Some(from) = between.from {
                            condition &= Package::departs_on.ge(from);
                        }
                        if let Some(until) = between.until {
                            condition &= Package::departs_on.le(until);
                        }
                        query.has_where(Booking::package, condition)
                    }),
                TrashedFilter::new().label("Deleted bookings"),
            ))
    }

    fn record_actions(actions: Actions<Self>) -> Actions<Self> {
        actions.group(
            ActionGroup::new()
                .add::<ViewAction>()
                .add::<EditAction>()
                .add::<DeleteAction>()
                .add::<RestoreBooking>(),
        )
    }

    fn toolbar_actions(actions: BulkActions<Self>) -> BulkActions<Self> {
        actions.add::<DeleteBulkAction>().add::<RestoreBookings>()
    }

    fn view_header_actions(actions: Actions<Self>) -> Actions<Self> {
        actions
            .add::<RecordFull>()
            .add::<RecordDeposit>()
            .add::<RecordBalance>()
            .add_url(invoice())
            .add_url(receipt())
            .add::<DeleteLatestPayment>()
            .add::<EditAction>()
    }

    fn relation_managers(
        managers: halogen::relation_manager::RelationManagers<Self>,
    ) -> halogen::relation_manager::RelationManagers<Self> {
        // The guests are listed in the page already; their names are corrected on the edit page.
        managers.add_with::<GuestsRelationManager>(|guests| guests.hidden_on(Operation::View))
    }
}

/// The invoice of a booking: a PDF, made when it is asked for.
fn invoice() -> UrlAction<Booking> {
    UrlAction::new("Invoice")
        .icon(Icon::FileText)
        .url_with(|booking: &Booking| Some(format!("/bookings/{}/invoice.pdf", booking.id)))
        .open_url_in_new_tab()
}

/// The receipt of the latest payment of a booking. Each payment's own receipt is linked in the payments list.
fn receipt() -> UrlAction<Booking> {
    UrlAction::new("Receipt")
        .icon(Icon::Receipt)
        .url_with(|booking: &Booking| {
            booking
                .payments
                .iter()
                .max_by_key(|payment| payment.id)
                .map(|payment| format!("/payments/{}/receipt.pdf", payment.id))
        })
        .open_url_in_new_tab()
}

/// A guest's name is edited on the booking. Nothing else of a guest is, and no guest is added or removed.
#[halogen::resource(
    model = BookingGuest,
    policy = BookingGuestPolicy,
    navigation = false,
    record_title_attribute = BookingGuest::name
)]
impl halogen::ResourceHooks for BookingGuestResource {
    fn query(query: Builder<BookingGuest>, user: Option<&User>, _: &()) -> Builder<BookingGuest> {
        BookingGuest::reachable_by(query, user)
    }

    fn form(form: Form<BookingGuest>) -> Form<BookingGuest> {
        form.components((TextInput::new(BookingGuest::name)
            .required()
            .max_length(255)
            .rule(Rule::custom(NoCardNumber)),))
    }

    fn table(table: Table<BookingGuest>) -> Table<BookingGuest> {
        table.columns((TextColumn::new(BookingGuest::name),))
    }
}

/// The guests of a booking, on its edit page, where a name is corrected.
#[halogen::relation_manager(
    relationship = Booking::guests,
    record_title_attribute = BookingGuest::name,
    icon = Icon::Users
)]
impl halogen::RelationManagerHooks for GuestsRelationManager {
    fn form(form: Form<BookingGuest>) -> Form<BookingGuest> {
        form.components((TextInput::new(BookingGuest::name)
            .required()
            .max_length(255)
            .rule(Rule::custom(NoCardNumber)),))
    }

    fn table(table: Table<BookingGuest>) -> Table<BookingGuest> {
        table.columns((
            TextColumn::new(BookingGuest::name),
            TextColumn::computed("price", |guest: &BookingGuest| {
                Money::from_sen(guest.price_sen).to_string()
            })
            .label("Price"),
        ))
    }
}
