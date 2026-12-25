//! What the demo's public pages say about departures. They all ask `Package::open`, so a page and a list never
//! disagree about what is open.

use std::collections::{HashMap, HashSet};

use laravel::lang;
use laravel::model::{ModelList, Relation};
use laravel::time::civil;
use serde::Serialize;

use crate::admin::resources::BookingResource;
use crate::models::{Booking, Flight, Package, PackageFlight, PriceRange, Tour};

/// A date as a visitor reads it: "4 Feb", with the year when it is not this year in Malaysia, in the visitor's language.
pub fn date_text(date: civil::Date) -> String {
    let month = match date.month() {
        1 => lang::get!("Jan"),
        2 => lang::get!("Feb"),
        3 => lang::get!("Mar"),
        4 => lang::get!("Apr"),
        5 => lang::get!("May"),
        6 => lang::get!("Jun"),
        7 => lang::get!("Jul"),
        8 => lang::get!("Aug"),
        9 => lang::get!("Sep"),
        10 => lang::get!("Oct"),
        11 => lang::get!("Nov"),
        _ => lang::get!("Dec"),
    };

    if date.year() == Package::today().year() {
        lang::get!(":day :month", day = date.day(), month = month)
    } else {
        lang::get!(":day :month :year", day = date.day(), month = month, year = date.year())
    }
}

/// The path and query of an address, so that a link keeps to the host the visitor is on, whatever `APP_URL` says.
fn path_of(url: &str) -> String {
    match url.split_once("://") {
        Some((_, rest)) => rest.find('/').map_or("/".to_string(), |at| rest[at..].to_string()),
        None => url.to_string(),
    }
}

/// "RM 2,180", or "from RM 2,180" where the prices of the departure differ.
pub fn price_label(range: PriceRange) -> String {
    if range.lowest == range.highest {
        range.lowest.to_string()
    } else {
        lang::get!("from :price", price = range.lowest.to_string())
    }
}

/// The open departures of the soonest date for each tour, soonest first, at most `limit` of them, each with its tour
/// and its prices. A tour has one, however many it has open.
pub async fn next_of_each_tour(limit: usize) -> laravel::Result<Vec<Package>> {
    let open = Package::open().get().await?;
    let mut seen = HashSet::new();
    let mut next: Vec<Package> = open
        .into_iter()
        .filter(|package| seen.insert(package.tour_id))
        .take(limit)
        .collect();
    next.load((Package::tour, Package::live_prices)).await?;

    Ok(next)
}

/// The soonest open departure of each of `tour_ids`, by tour id, with its prices.
pub async fn next_of(tour_ids: Vec<u64>) -> laravel::Result<HashMap<u64, Package>> {
    let mut next: HashMap<u64, Package> = HashMap::new();
    let open = Package::open()
        .filter(Package::tour_id.is_in(tour_ids))
        .with(Package::live_prices)
        .get()
        .await?;
    for package in open {
        next.entry(package.tour_id).or_insert(package);
    }

    Ok(next)
}

/// The date and the lowest price of a tour's next departure, as a tour card carries them.
#[derive(Serialize)]
pub struct Next {
    pub date: String,
    pub price: String,
}

impl Next {
    pub fn of(package: &Package) -> Option<Next> {
        Some(Next {
            date: date_text(package.departs_on),
            price: price_label(package.price_range()?),
        })
    }
}

/// One price of a departure, by name.
#[derive(Serialize)]
struct Fare {
    name: String,
    amount: String,
    /// No seat is left at this price.
    sold_out: bool,
}

/// An open departure as the tour page lists it: the days out and back, each price by name, and the flights.
#[derive(Serialize)]
pub struct DepartureView {
    /// Where "Book" goes: the booking form with this departure chosen. Empty when no price has a seat left.
    book_url: Option<String>,
    package_id: u64,
    out: String,
    back: String,
    prices: Vec<Fare>,
    flights: Vec<String>,
}

/// The open departures of `tour`, soonest first, in one query for the packages and one for each of what belongs
/// to them: prices, flights and their airports. The seats taken are counted for all the prices in one query.
pub async fn of_tour(tour: &Tour) -> laravel::Result<Vec<DepartureView>> {
    let packages = Package::open()
        .filter(Package::tour_id.eq(tour.id))
        .with((
            Package::live_prices,
            Package::package_flights
                .query(|links| links.order_by(PackageFlight::position).order_by(PackageFlight::id))
                .with(PackageFlight::flight.with((Flight::departure_airport, Flight::arrival_airport))),
        ))
        .get()
        .await?;

    let price_ids: Vec<u64> = packages
        .iter()
        .flat_map(|package| package.live_prices.iter().map(|price| price.id))
        .collect();
    let taken = Booking::seats_taken_of(price_ids).await?;
    let sold_out = |price: &crate::models::PackagePrice| {
        price.seats.saturating_sub(taken.get(&price.id).copied().unwrap_or(0)) == 0
    };

    Ok(packages
        .iter()
        .map(|package| DepartureView {
            package_id: package.id,
            book_url: package
                .live_prices
                .iter()
                .any(|price| price.is_active && !sold_out(price))
                .then(|| {
                    BookingResource::create_url_with(|data| {
                        data.insert(Booking::package_id, package.id);
                    })
                    .ok()
                    .map(|url| path_of(&url))
                })
                .flatten(),
            out: date_text(package.departs_on),
            back: date_text(package.returns_on(tour)),
            prices: package
                .live_prices
                .iter()
                .filter(|price| price.is_active)
                .map(|price| Fare {
                    name: price.name.clone(),
                    amount: crate::models::Money::from_sen(price.price_sen).to_string(),
                    sold_out: sold_out(price),
                })
                .collect(),
            flights: package
                .package_flights
                .iter()
                .filter(|link| link.flight.deleted_at.is_none())
                .map(|link| link.flight.line())
                .collect(),
        })
        .collect())
}
