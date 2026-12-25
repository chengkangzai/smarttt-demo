use std::collections::HashMap;

use halogen::Icon;
use halogen::action::{
    ActionGroup, Actions, BulkActions, DeleteAction, DeleteBulkAction, EditAction, RestoreAction, RestoreBulkAction,
    ViewAction,
};
use halogen::entries::RepeatableEntry;
use halogen::entries::{IconEntry, Infolist, TextEntry};
use halogen::form::{DatePicker, Form, Repeater, Rules, Section, Select, TextInput, Toggle};
use halogen::table::{
    DateFilter, IconColumn, SelectFilter, SortDirection, Table, TernaryFilter, TextColumn, TrashedFilter,
};
use laravel::db::Builder;
use laravel::model::Relation;
use laravel::time::civil;
use laravel::validation::{Field, Rule, RuleError, ValidationRule};

use crate::models::money::input as money;
use crate::models::{
    Booking, BookingGuest, Flight, Money, Package, PackageFlight, PackageFlightPolicy, PackagePolicy, PackagePrice,
    PackagePricePolicy, Tour, User,
};

/// A new package leaves today or later in Malaysia. An old one is edited like any other, so only a create asks.
struct NotInThePast;

impl ValidationRule for NotInThePast {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let day = field
            .value
            .and_then(|value| value.as_str()?.parse::<civil::Date>().ok());

        match day {
            Some(day) if day < Package::today() => Err(RuleError::invalid("A new package can't leave in the past.")),
            _ => Ok(()),
        }
    }
}

/// A package with bookings, the deleted ones too, stays on its tour: the bookings name it.
struct KeepsTourWithBookings {
    package_id: u64,
    tour_id: u64,
}

impl ValidationRule for KeepsTourWithBookings {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let submitted = field.value.and_then(|value| {
            value
                .as_number()
                .and_then(|number| number.as_u64())
                .or_else(|| value.as_str()?.parse::<u64>().ok())
        });
        if submitted.is_some_and(|tour| tour != self.tour_id)
            && Booking::query()
                .filter(Booking::package_id.eq(self.package_id))
                .exists()
                .await?
        {
            return Err(RuleError::invalid(
                "This package has bookings, so it can't move to another tour.",
            ));
        }

        Ok(())
    }
}

/// The day each package returns, by package id, from its tour's days.
async fn return_dates(ids: Vec<u64>) -> laravel::Result<HashMap<u64, String>> {
    let packages = Package::query()
        .filter(Package::id.is_in(ids))
        .with(Package::tour)
        .get()
        .await?;

    Ok(packages
        .iter()
        .map(|package| {
            (
                package.id,
                package.returns_on(&package.tour).strftime("%b %-d, %Y").to_string(),
            )
        })
        .collect())
}

/// What each price costs, by price id.
async fn amounts(ids: Vec<u64>) -> laravel::Result<HashMap<u64, String>> {
    let prices = PackagePrice::query().filter(PackagePrice::id.is_in(ids)).get().await?;

    Ok(prices
        .into_iter()
        .map(|price| (price.id, Money::from_sen(price.price_sen).to_string()))
        .collect())
}

/// The flights of each package, by package id, each on a line in the order they are flown. Halogen shows the HTML of a
/// loaded entry as it is, so the text is escaped here. Customers see these lines too: they come from the package, and
/// need no permission to list flights.
async fn flight_lines(ids: Vec<u64>) -> laravel::Result<HashMap<u64, String>> {
    let links = PackageFlight::query()
        .filter(PackageFlight::package_id.is_in(ids))
        .order_by(PackageFlight::package_id)
        .order_by(PackageFlight::position)
        .order_by(PackageFlight::id)
        .with(PackageFlight::flight.with((Flight::departure_airport, Flight::arrival_airport)))
        .get()
        .await?;
    let mut lines: HashMap<u64, String> = HashMap::new();
    for link in links.into_iter().filter(|link| link.flight.deleted_at.is_none()) {
        let line = link
            .flight
            .line()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        lines
            .entry(link.package_id)
            .or_default()
            .push_str(&format!("<div>{line}</div>"));
    }

    Ok(lines)
}

/// A price with guests, of a booking deleted or not, can't be removed: the guests name it.
async fn keeps_guests(price: &PackagePrice) -> laravel::Result<()> {
    if BookingGuest::hold_price(price.id).await? {
        return Err(crate::models::invalid(
            "live_prices",
            format!("{} has guests, so it can't be removed.", price.name),
        ));
    }

    Ok(())
}

/// The seats of a price can't go below the seats taken. The count is read under a lock, and the save has just locked
/// the price's row, so a booking made at the same moment waits for it.
async fn keeps_seats(price: &PackagePrice) -> laravel::Result<()> {
    let taken = Booking::seats_taken_locked(vec![price.id])
        .await?
        .get(&price.id)
        .copied()
        .unwrap_or(0);
    if price.seats < taken {
        return Err(crate::models::invalid(
            "live_prices",
            format!(
                "{}: {taken} seats are taken, so the seats can't be fewer than {taken}.",
                price.name
            ),
        ));
    }

    Ok(())
}

/// One departure of a tour, kept by the admins their role allows.
#[halogen::resource(
    model = Package,
    policy = PackagePolicy,
    navigation_icon = Icon::Package,
    record_title_attribute = Package::departs_on,
    soft_deletes = Package::deleted_at
)]
impl halogen::ResourceHooks for PackageResource {
    fn query(query: Builder<Package>, user: Option<&User>, _: &()) -> Builder<Package> {
        Package::reachable_by(query, user).with(Package::live_prices)
    }

    fn rules(_user: &User, record: Option<&Package>) -> Rules<Package> {
        match record {
            None => Rules::new().field(Package::departs_on, [Rule::custom(NotInThePast).into()]),
            Some(package) => Rules::new().field(
                Package::tour_id,
                [Rule::custom(KeepsTourWithBookings {
                    package_id: package.id,
                    tour_id: package.tour_id,
                })
                .into()],
            ),
        }
    }

    /// A package with bookings stays, the deleted bookings included, since a booking can come back. The screen still
    /// offers Delete, so that a click says why.
    async fn before_delete(package: &Package, _user: &User) -> laravel::Result<()> {
        if Booking::hold_package(package.id).await? {
            return Err(laravel::abort_with(
                409,
                "This package has bookings, so it can't be deleted.",
            ));
        }

        Ok(())
    }

    fn form(form: Form<Package>) -> Form<Package> {
        form.components((
            Section::new("Departure").columns(2).schema((
                Select::relationship(Package::tour_id, Tour::name)
                    .label("Tour")
                    .searchable()
                    .required(),
                DatePicker::new(Package::departs_on).required(),
                Toggle::new(Package::is_active).default(true),
            )),
            Section::new("Prices").schema((Repeater::has_many(Package::live_prices)
                .label("Prices")
                .schema(|price: Form<PackagePrice>| {
                    price.columns(2).components((
                        TextInput::new(PackagePrice::name)
                            .required()
                            .max_length(255)
                            .datalist(["Adult", "Child", "Senior"]),
                        TextInput::new(PackagePrice::price_sen)
                            .label("Price")
                            .prefix("RM")
                            .required()
                            .format_state_with(money::to_ringgit)
                            .dehydrate_state_with(money::to_sen)
                            .rule(Rule::custom(money::IsAPrice)),
                        TextInput::new(PackagePrice::seats).required().min_value(0),
                        Toggle::new(PackagePrice::is_active).default(true),
                    ))
                })
                .item_label(PackagePrice::name)
                .before_delete(async |price: &PackagePrice, _user: &User| keeps_guests(price).await)
                .after_save(async |price: &PackagePrice, _user: &User| keeps_seats(price).await)
                .min_items(1)
                .default_items(3)
                .add_action_label("Add a price"),)),
            Section::new("Flights").schema((Repeater::has_many(Package::package_flights)
                .label("Flights")
                .schema(|link: Form<PackageFlight>| {
                    link.components((Select::relationship(PackageFlight::flight_id, Flight::number)
                        .label("Flight")
                        .searchable()
                        .required()
                        .distinct()
                        .option_label_with(|flight: &Flight| {
                            format!("{}, {}", flight.number, flight.departs_at.strftime("%-d %b %H:%M"))
                        }),))
                })
                .order_column(PackageFlight::position)
                .reorderable_with_buttons()
                .add_action_label("Add a flight"),)),
        ))
    }

    fn infolist(infolist: Infolist<Package>) -> Infolist<Package> {
        infolist.components((
            Section::new("Departure").columns(2).schema((
                TextEntry::relationship(Package::tour, Tour::name),
                TextEntry::new(Package::departs_on).label("Departs").date(),
                TextEntry::loaded("returns", |package: &Package| package.id, return_dates).label("Returns"),
                IconEntry::new(Package::is_active).label("Active").boolean(),
            )),
            RepeatableEntry::relationship(Package::live_prices)
                .label("Prices")
                .schema((
                    TextEntry::new(PackagePrice::name),
                    TextEntry::loaded("amount", |price: &PackagePrice| price.id, amounts).label("Price"),
                    TextEntry::new(PackagePrice::seats),
                    IconEntry::new(PackagePrice::is_active).label("Active").boolean(),
                ))
                .column_span_full(),
            TextEntry::loaded("flights", |package: &Package| package.id, flight_lines)
                .label("Flights")
                .html()
                .placeholder("No flights"),
        ))
    }

    fn table(table: Table<Package>) -> Table<Package> {
        table
            .columns((
                TextColumn::relationship(Package::tour, Tour::name)
                    .label("Tour")
                    .searchable(),
                TextColumn::new(Package::departs_on).label("Departs").date().sortable(),
                TextColumn::computed("price_range", |package: &Package| {
                    package.price_range().map(|range| range.to_string()).unwrap_or_default()
                })
                .label("Prices"),
                TextColumn::computed("seats", |package: &Package| package.seats()).label("Seats"),
                IconColumn::new(Package::is_active).label("Active").boolean(),
            ))
            .filters((
                SelectFilter::relationship(Package::tour, Tour::name).label("Tour"),
                TernaryFilter::new(Package::is_active).label("Active"),
                DateFilter::new(Package::departs_on).label("Departs"),
                TrashedFilter::new().label("Deleted packages"),
            ))
            .default_sort(Package::departs_on, SortDirection::Asc)
    }

    fn record_actions(actions: Actions<Self>) -> Actions<Self> {
        actions.group(
            ActionGroup::new()
                .add::<ViewAction>()
                .add::<EditAction>()
                .add::<DeleteAction>()
                .add::<RestoreAction>(),
        )
    }

    fn toolbar_actions(actions: BulkActions<Self>) -> BulkActions<Self> {
        actions.add::<DeleteBulkAction>().add::<RestoreBulkAction>()
    }
}

/// Prices are edited inside their package's form, which needs a resource to write them with. It has no place in the
/// sidebar.
#[halogen::resource(
    model = PackagePrice,
    policy = PackagePricePolicy,
    navigation = false,
    record_title_attribute = PackagePrice::name
)]
impl halogen::ResourceHooks for PackagePriceResource {
    fn query(query: Builder<PackagePrice>, user: Option<&User>, _: &()) -> Builder<PackagePrice> {
        PackagePrice::reachable_by(query, user)
    }

    fn form(form: Form<PackagePrice>) -> Form<PackagePrice> {
        form.components((
            TextInput::new(PackagePrice::name).required().max_length(255),
            TextInput::new(PackagePrice::seats).required().min_value(0),
            Toggle::new(PackagePrice::is_active).default(true),
        ))
    }

    fn table(table: Table<PackagePrice>) -> Table<PackagePrice> {
        table.columns((TextColumn::new(PackagePrice::name).searchable(),))
    }
}

/// The flights of a package are picked and ordered inside its form, which needs a resource to write them with. It
/// has no place in the sidebar.
#[halogen::resource(
    model = PackageFlight,
    policy = PackageFlightPolicy,
    navigation = false,
    record_title_attribute = PackageFlight::position
)]
impl halogen::ResourceHooks for PackageFlightResource {
    fn form(form: Form<PackageFlight>) -> Form<PackageFlight> {
        form.components((TextInput::new(PackageFlight::position).required().min_value(1),))
    }

    fn table(table: Table<PackageFlight>) -> Table<PackageFlight> {
        table.columns((TextColumn::new(PackageFlight::position),))
    }
}
