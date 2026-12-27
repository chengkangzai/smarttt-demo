use laravel::auth::{Access, policy};
use laravel::db::{Builder, Condition};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, Relation, create, factory, model};
use laravel::time::{Timestamp, ToSpan, civil};

use crate::models::{Action, Area, Flight, Money, Tour, User, screen_of};

/// One departure of a tour: the day it leaves, what it costs and the flights it uses.
#[model]
pub struct Package {
    pub id: u64,
    pub tour_id: u64,
    pub departs_on: civil::Date,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    #[belongs_to]
    pub tour: BelongsTo<Tour>,
    #[has_many]
    pub prices: HasMany<PackagePrice>,
    /// The prices an admin sees and edits, which leave out the ones deleted before.
    #[has_many(filter = PackagePrice::deleted_at.is_null())]
    pub live_prices: HasMany<PackagePrice>,
    #[has_many]
    pub package_flights: HasMany<PackageFlight>,
}

impl Package {
    /// Today's date in Malaysia, where every departure leaves from. The clock and the server run on UTC, so the date is
    /// taken in Malaysia's time zone: from 16:00 UTC on, it is already tomorrow.
    pub fn today() -> civil::Date {
        laravel::now()
            .in_tz("Asia/Kuala_Lumpur")
            .map(|now| now.date())
            .unwrap_or_else(|_| laravel::time::today())
    }

    /// The open departures, soonest first: active packages of a public tour that leave today or later in Malaysia and
    /// have an active price. Only these are public. Everywhere a page or a list asks what is open, it asks here.
    pub fn open() -> Builder<Package> {
        Self::open_among(Package::query())
            .order_by(Package::departs_on)
            .order_by(Package::id)
    }

    /// `query` narrowed to the open departures.
    pub fn open_among(query: Builder<Package>) -> Builder<Package> {
        query.filter(Self::is_open())
    }

    /// The condition that makes a departure open, for a query on packages or on what belongs to one.
    pub fn is_open() -> Condition {
        Package::is_active.eq(true)
            & Package::deleted_at.is_null()
            & Package::departs_on.ge(Self::today())
            & Package::tour.exists_where(Tour::is_active.eq(true) & Tour::deleted_at.is_null())
            & Package::prices.exists_where(PackagePrice::is_active.eq(true) & PackagePrice::deleted_at.is_null())
    }

    /// The packages `user` reaches in the panel. Whoever may not see the hidden ones sees the open departures,
    /// however they ask: by list, search, filter or address.
    pub fn reachable_by(query: Builder<Package>, user: Option<&User>) -> Builder<Package> {
        let sees_hidden = user.is_some_and(|user| user.may(Area::Packages, Action::SeeHidden));

        query.when(!sees_hidden, Self::open_among)
    }

    /// The active ones among the package's loaded prices.
    fn active_prices(&self) -> impl Iterator<Item = &PackagePrice> {
        self.live_prices.iter().filter(|price| price.is_active)
    }

    /// What the package costs, over its active prices, which must be loaded: `None` when it has none. A package whose
    /// prices all agree has a range of one amount.
    pub fn price_range(&self) -> Option<PriceRange> {
        let sen = || self.active_prices().map(|price| price.price_sen);

        Some(PriceRange {
            lowest: Money::from_sen(sen().min()?),
            highest: Money::from_sen(sen().max()?),
        })
    }

    /// The seats of the package's active prices, which must be loaded.
    pub fn seats(&self) -> u32 {
        self.active_prices().map(|price| price.seats).sum()
    }

    /// The day the travellers fly home: the departure day and the rest of the tour's days.
    pub fn returns_on(&self, tour: &Tour) -> civil::Date {
        self.departs_on
            .saturating_add(i64::from(tour.days.saturating_sub(1)).days())
    }

    /// The package's flights in the order they are flown.
    pub fn ordered_flights(&self) -> Builder<PackageFlight> {
        self.package_flights()
            .order_by(PackageFlight::position)
            .order_by(PackageFlight::id)
    }
}

/// Who may do what with the packages comes from the permission table. Without `AGENCY_FEATURES` the screens do not
/// exist. A package that has left, or is inactive, is still edited or deleted like any other; the public never sees it.
pub struct PackagePolicy;

#[policy]
impl PackagePolicy {
    /// The history of a record is read by those who read the log, whatever they may do with the record.
    pub fn view_activity(user: &User, _record: &Package) -> bool {
        user.may(Area::Activity, Action::View)
    }

    pub fn view_any(user: &User) -> Access {
        screen_of(user, Area::Packages, Action::List, "packages")
    }

    pub fn view(user: &User, _package: &Package) -> Access {
        screen_of(user, Area::Packages, Action::View, "packages")
    }

    pub fn create(user: &User) -> Access {
        screen_of(user, Area::Packages, Action::Create, "packages")
    }

    pub fn update(user: &User, _package: &Package) -> Access {
        screen_of(user, Area::Packages, Action::Update, "packages")
    }

    pub fn delete(user: &User, _package: &Package) -> Access {
        screen_of(user, Area::Packages, Action::Delete, "packages")
    }

    pub fn restore(user: &User, _package: &Package) -> Access {
        screen_of(user, Area::Packages, Action::Restore, "packages")
    }

    pub fn force_delete(_user: &User, _package: &Package) -> Access {
        Access::deny("Packages stay in the trash so they can be restored.")
    }
}

/// The lowest and the highest price of a package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PriceRange {
    pub lowest: Money,
    pub highest: Money,
}

impl std::fmt::Display for PriceRange {
    /// "RM 2,180 to RM 2,460", or one amount when they agree.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.lowest == self.highest {
            write!(f, "{}", self.lowest)
        } else {
            write!(f, "{} to {}", self.lowest, self.highest)
        }
    }
}

/// A fare of a package: "Adult twin share", what it costs in whole sen and how many seats it has.
#[model]
pub struct PackagePrice {
    pub id: u64,
    pub package_id: u64,
    pub name: String,
    pub price_sen: u32,
    pub seats: u32,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    #[belongs_to]
    pub package: BelongsTo<Package>,
}

impl PackagePrice {
    /// The prices `user` reaches in the panel. Whoever may not see the hidden packages sees only the active prices of
    /// the open departures.
    pub fn reachable_by(query: Builder<PackagePrice>, user: Option<&User>) -> Builder<PackagePrice> {
        let sees_hidden = user.is_some_and(|user| user.may(Area::Packages, Action::SeeHidden));

        query.when(!sees_hidden, |query| {
            query
                .filter(PackagePrice::is_active.eq(true) & PackagePrice::deleted_at.is_null())
                .has_where(PackagePrice::package, Package::is_open())
        })
    }
}

/// The prices belong to their package, so the same people keep them.
pub struct PackagePricePolicy;

#[policy]
impl PackagePricePolicy {
    /// The history of a record is read by those who read the log, whatever they may do with the record.
    pub fn view_activity(user: &User, _record: &PackagePrice) -> bool {
        user.may(Area::Activity, Action::View)
    }

    pub fn view_any(user: &User) -> Access {
        screen_of(user, Area::Packages, Action::List, "prices")
    }

    pub fn view(user: &User, _price: &PackagePrice) -> Access {
        screen_of(user, Area::Packages, Action::View, "prices")
    }

    pub fn create(user: &User) -> Access {
        screen_of(user, Area::Packages, Action::Update, "prices")
    }

    pub fn update(user: &User, _price: &PackagePrice) -> Access {
        screen_of(user, Area::Packages, Action::Update, "prices")
    }

    pub fn delete(user: &User, _price: &PackagePrice) -> Access {
        screen_of(user, Area::Packages, Action::Update, "prices")
    }
}

/// The flights of a package are chosen while the package is edited, but only people who see flights list them.
pub struct PackageFlightPolicy;

#[policy]
impl PackageFlightPolicy {
    /// The history of a record is read by those who read the log, whatever they may do with the record.
    pub fn view_activity(user: &User, _record: &PackageFlight) -> bool {
        user.may(Area::Activity, Action::View)
    }

    pub fn view_any(user: &User) -> Access {
        screen_of(user, Area::Flights, Action::List, "flights")
    }

    pub fn view(user: &User, _link: &PackageFlight) -> Access {
        screen_of(user, Area::Flights, Action::View, "flights")
    }

    pub fn create(user: &User) -> Access {
        screen_of(user, Area::Packages, Action::Update, "the flights of a package")
    }

    pub fn update(user: &User, _link: &PackageFlight) -> Access {
        screen_of(user, Area::Packages, Action::Update, "the flights of a package")
    }

    pub fn delete(user: &User, _link: &PackageFlight) -> Access {
        screen_of(user, Area::Packages, Action::Update, "the flights of a package")
    }
}

/// A flight in a package, with its place among the package's flights from 1. A signed number because the panel keeps the order in one.
#[model(table = "flight_package")]
pub struct PackageFlight {
    pub id: u64,
    pub package_id: u64,
    pub flight_id: u64,
    pub position: i32,

    #[belongs_to]
    pub package: BelongsTo<Package>,
    #[belongs_to]
    pub flight: BelongsTo<Flight>,
}

#[factory(Package)]
pub struct PackageFactory;

impl PackageFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<Package> {
        create!(Package {
            tour: Tour::factory(),
            departs_on: laravel::time::today().saturating_add(30.days()),
        })
    }

    pub fn inactive(self) -> Self {
        self.state(|package, _| package.is_active(false))
    }

    pub fn deleted(self) -> Self {
        self.state(|package, _| package.deleted_at(laravel::now()))
    }
}

#[factory(PackagePrice)]
pub struct PackagePriceFactory;

impl PackagePriceFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<PackagePrice> {
        create!(PackagePrice {
            package: Package::factory(),
            name: "Adult twin share",
            price_sen: fake.number(100_000..=900_000),
            seats: fake.number(1..=20),
        })
    }

    pub fn inactive(self) -> Self {
        self.state(|price, _| price.is_active(false))
    }

    pub fn deleted(self) -> Self {
        self.state(|price, _| price.deleted_at(laravel::now()))
    }
}

#[factory(PackageFlight)]
pub struct PackageFlightFactory;

impl PackageFlightFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<PackageFlight> {
        create!(PackageFlight {
            package: Package::factory(),
            flight: Flight::factory(),
            position: 1,
        })
    }
}
