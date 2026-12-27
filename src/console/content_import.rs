use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use laravel::console::{Console, command};
use laravel::db::{self, values};
use laravel::storage;
use laravel::time::{Timestamp, ToSpan, civil};
use serde::Deserialize;
use serde_json::json;

use crate::models::{Airline, Airport, Feedback, Highlight, Setting, Tour};

#[derive(Deserialize)]
pub(crate) struct Export {
    pub(crate) tours: Vec<TourRow>,
    pub(crate) feedback: Vec<FeedbackRow>,
    pub(crate) settings: SettingsRow,
    /// Only the demo's sample content has users.
    #[serde(default)]
    pub(crate) users: Vec<UserRow>,
    /// Only the demo's sample content has bookings.
    #[serde(default)]
    pub(crate) bookings: Vec<BookingRow>,
}

/// A sample booking of a departure of a tour, by the tour's slug and the departure's place in the tour's list, made by
/// and for the users with these email addresses. Its dates are the days before the reset, so that they follow it. Its
/// guests name the price they hold by its place in the departure's list, and each payment is only a kind: the amount
/// is what the rules would have recorded.
#[derive(Deserialize)]
pub(crate) struct BookingRow {
    tour: String,
    departure: usize,
    customer: Option<String>,
    made_by: String,
    contact_name: String,
    contact_phone: String,
    notes: Option<String>,
    made_days_ago: i64,
    deleted_days_ago: Option<i64>,
    guests: Vec<GuestRow>,
    payments: Vec<PaymentRow>,
}

#[derive(Deserialize)]
pub(crate) struct GuestRow {
    name: String,
    price: usize,
}

#[derive(Deserialize)]
pub(crate) struct PaymentRow {
    kind: String,
    method: String,
    card_last_four: Option<String>,
    days_ago: i64,
}

#[derive(Deserialize)]
pub(crate) struct UserRow {
    pub(crate) name: String,
    pub(crate) email: String,
    pub(crate) role: String,
}

#[derive(Deserialize)]
pub(crate) struct TourRow {
    id: u64,
    tour_code: String,
    name: String,
    slug: String,
    category: String,
    days: u32,
    nights: u32,
    is_active: bool,
    thumbnail_path: Option<String>,
    itinerary_path: Option<String>,
    countries: Vec<String>,
    created_at: String,
    deleted_at: Option<String>,
    highlights: Vec<HighlightRow>,
    /// Only the demo's sample content has departures.
    #[serde(default)]
    packages: Vec<PackageRow>,
}

/// A departure of a tour, stored as the days after the reset that it leaves, so that it is still ahead at the next one.
#[derive(Deserialize)]
pub(crate) struct PackageRow {
    day: i64,
    prices: Vec<PriceRow>,
    flights: Vec<FlightRow>,
}

#[derive(Deserialize)]
pub(crate) struct PriceRow {
    name: String,
    price_sen: u32,
    seats: u32,
}

/// A flight of a departure. Its times are the days after the departure day and the clock on the ticket, as
/// `[day, "HH:MM"]`.
#[derive(Deserialize)]
pub(crate) struct FlightRow {
    number: String,
    airline: String,
    from: String,
    to: String,
    r#type: String,
    class: String,
    departs: (i64, String),
    arrives: (i64, String),
    price_sen: u32,
}

#[derive(Deserialize)]
pub(crate) struct HighlightRow {
    id: u64,
    place: String,
    description: String,
    order: i32,
    deleted_at: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct FeedbackRow {
    id: u64,
    name: Option<String>,
    content: String,
    images: Vec<String>,
    is_listed: bool,
    created_at: String,
    deleted_at: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct SettingsRow {
    site_name: String,
    company_phone: String,
    company_email: String,
    company_address: Option<String>,
    default_language: String,
    multi_language_enable: bool,
    facebook_enable: bool,
    facebook_link: String,
    instagram_enable: bool,
    instagram_link: String,
    whatsapp_enable: bool,
    whatsapp_link: String,
    twitter_enable: bool,
    twitter_link: String,
    tour_categories: Vec<String>,
    default_tour_days: u32,
    default_tour_nights: u32,
    default_tour_active: bool,
}

#[derive(Default)]
pub(crate) struct Counts {
    imported: usize,
    skipped: usize,
    deleted: usize,
}

/// Import the content exported from the old site. Rows that already exist are left alone.
#[command("content:import")]
pub async fn content_import(
    /// The directory holding content.json and its files directory.
    #[arg(long, default_value = "database/content")]
    path: PathBuf,
    console: &mut Console,
) -> laravel::Result<()> {
    let (export, files) = read_export(&path, &path.join("files")).await?;
    let uploaded = upload_files(&path.join("files"), &files).await?;

    let (tours, highlights, feedback, setting_imported) = db::transaction(async |_| {
        let tours = import_tours(&export.tours).await?;
        let highlights = import_highlights(&export.tours).await?;
        let feedback = import_feedback(&export.feedback).await?;
        let setting = import_settings(&export.settings).await?;

        Ok::<_, laravel::Error>((tours, highlights, feedback, setting))
    })
    .await?;

    console.line(format!("Tours: {} imported, {} skipped", tours.imported, tours.skipped));
    console.line(format!(
        "Highlights: {} imported ({} deleted), {} skipped",
        highlights.imported, highlights.deleted, highlights.skipped
    ));
    console.line(format!(
        "Feedback: {} imported, {} skipped",
        feedback.imported, feedback.skipped
    ));
    console.line(format!(
        "Settings: {}",
        if setting_imported { "imported" } else { "kept" }
    ));
    console.line(format!("Files: {uploaded} uploaded, {} kept", files.len() - uploaded));

    Ok(())
}

/// Reads `content.json` from `dir` and checks that every file it refers to exists under `files`.
pub(crate) async fn read_export(dir: &Path, files: &Path) -> laravel::Result<(Export, Vec<String>)> {
    let json = tokio::fs::read(dir.join("content.json"))
        .await
        .map_err(|error| laravel::Error::msg(format!("Cannot read {}: {error}", dir.join("content.json").display())))?;
    let export: Export = serde_json::from_slice(&json)?;

    let referenced = referenced_files(&export)?;
    check_files_exist(files, &referenced).await?;

    Ok((export, referenced))
}

/// Puts the files that the public disk lacks there, and returns how many it uploaded.
pub(crate) async fn upload_files(root: &Path, files: &[String]) -> laravel::Result<usize> {
    let disk = storage::disk("public")?;
    let mut uploaded = 0;
    for file in files {
        if disk.exists(file).await? {
            continue;
        }
        disk.put(file, tokio::fs::read(root.join(file)).await?).await?;
        uploaded += 1;
    }

    Ok(uploaded)
}

/// Every file path the export refers to, once each, in a stable order.
fn referenced_files(export: &Export) -> laravel::Result<Vec<String>> {
    let tour_files = export
        .tours
        .iter()
        .flat_map(|tour| [&tour.thumbnail_path, &tour.itinerary_path])
        .flatten();
    let feedback_files = export.feedback.iter().flat_map(|feedback| &feedback.images);

    let mut files: Vec<String> = Vec::new();
    for file in tour_files.chain(feedback_files) {
        if !is_safe_path(file) {
            return Err(laravel::Error::msg(format!("Unsafe file path in content.json: {file}")));
        }
        if !files.contains(file) {
            files.push(file.clone());
        }
    }

    Ok(files)
}

fn is_safe_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && path.split('/').all(|segment| !segment.is_empty() && segment != "..")
}

async fn check_files_exist(root: &Path, files: &[String]) -> laravel::Result<()> {
    let mut missing = Vec::new();
    for file in files {
        if !tokio::fs::metadata(root.join(file))
            .await
            .is_ok_and(|meta| meta.is_file())
        {
            missing.push(file.as_str());
        }
    }

    if missing.is_empty() {
        return Ok(());
    }

    Err(laravel::Error::msg(format!(
        "Missing file(s) under {}: {}",
        root.display(),
        missing.join(", ")
    )))
}

fn timestamp(value: &str) -> laravel::Result<Timestamp> {
    let utc = format!("{}Z", value.replacen(' ', "T", 1));

    utc.parse()
        .map_err(|_| laravel::Error::msg(format!("Invalid timestamp in content.json: {value}")))
}

fn optional_timestamp(value: &Option<String>) -> laravel::Result<Option<Timestamp>> {
    value.as_deref().map(timestamp).transpose()
}

pub(crate) async fn import_tours(tours: &[TourRow]) -> laravel::Result<Counts> {
    let existing: HashSet<u64> = Tour::query().get().await?.into_iter().map(|tour| tour.id).collect();
    let mut counts = Counts::default();
    let mut rows = Vec::new();

    for tour in tours {
        if existing.contains(&tour.id) {
            counts.skipped += 1;
            continue;
        }
        let created_at = timestamp(&tour.created_at)?;
        rows.push(values! {
            id: tour.id,
            tour_code: &tour.tour_code,
            name: &tour.name,
            slug: &tour.slug,
            category: &tour.category,
            days: tour.days,
            nights: tour.nights,
            is_active: tour.is_active,
            thumbnail_path: &tour.thumbnail_path,
            itinerary_path: &tour.itinerary_path,
            countries: json!(tour.countries),
            created_at: created_at,
            updated_at: created_at,
            deleted_at: optional_timestamp(&tour.deleted_at)?,
        });
        counts.imported += 1;
        counts.deleted += usize::from(tour.deleted_at.is_some());
    }

    if !rows.is_empty() {
        db::table("tours").insert(rows).await?;
    }

    Ok(counts)
}

/// Puts the sample departures of `tours` in, counting their days from `today`: the packages, their prices, and the
/// flights, each in the order the file lists them. The airlines and airports are the lists a migration loaded.
pub(crate) async fn import_packages(tours: &[TourRow], today: civil::Date) -> laravel::Result<()> {
    let airlines: HashMap<String, u64> = Airline::query()
        .get()
        .await?
        .into_iter()
        .map(|airline| (airline.iata, airline.id))
        .collect();
    let airports: HashMap<String, u64> = Airport::query()
        .get()
        .await?
        .into_iter()
        .map(|airport| (airport.iata, airport.id))
        .collect();
    let find = |list: &HashMap<String, u64>, kind: &str, iata: &str| {
        list.get(iata)
            .copied()
            .ok_or_else(|| laravel::Error::msg(format!("content.json names the {kind} {iata}, which the list lacks")))
    };
    let clock = |departure: i64, (day, time): &(i64, String)| -> laravel::Result<civil::DateTime> {
        let date = today.checked_add((departure + day).days())?;
        let (hour, minute) = time
            .split_once(':')
            .and_then(|(hour, minute)| Some((hour.parse().ok()?, minute.parse().ok()?)))
            .ok_or_else(|| laravel::Error::msg(format!("Invalid time in content.json: {time}")))?;

        Ok(date.at(hour, minute, 0, 0))
    };

    let now = laravel::now().timestamp();
    let (mut packages, mut prices, mut flights, mut links) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for tour in tours {
        for package in &tour.packages {
            let package_id = packages.len() as u64 + 1;
            packages.push(values! {
                id: package_id,
                tour_id: tour.id,
                departs_on: today.checked_add(package.day.days())?,
                is_active: true,
                created_at: now,
                updated_at: now,
            });
            for price in &package.prices {
                prices.push(values! {
                    package_id: package_id,
                    name: &price.name,
                    price_sen: price.price_sen,
                    seats: price.seats,
                    is_active: true,
                    created_at: now,
                    updated_at: now,
                });
            }
            for (position, flight) in package.flights.iter().enumerate() {
                let flight_id = flights.len() as u64 + 1;
                flights.push(values! {
                    id: flight_id,
                    airline_id: find(&airlines, "airline", &flight.airline)?,
                    number: &flight.number,
                    departure_airport_id: find(&airports, "airport", &flight.from)?,
                    arrival_airport_id: find(&airports, "airport", &flight.to)?,
                    departs_at: clock(package.day, &flight.departs)?,
                    arrives_at: clock(package.day, &flight.arrives)?,
                    "class": &flight.class,
                    "type": &flight.r#type,
                    price_sen: flight.price_sen,
                    created_at: now,
                    updated_at: now,
                });
                links.push(values! {
                    package_id: package_id,
                    flight_id: flight_id,
                    position: position as u32 + 1,
                });
            }
        }
    }

    // The flights come before the packages' links to them, and the packages before their prices.
    for (table, rows) in [
        ("packages", packages),
        ("package_prices", prices),
        ("flights", flights),
        ("flight_package", links),
    ] {
        if !rows.is_empty() {
            db::table(table).insert(rows).await?;
        }
    }

    Ok(())
}

pub(crate) async fn import_highlights(tours: &[TourRow]) -> laravel::Result<Counts> {
    let existing: HashSet<u64> = Highlight::query()
        .get()
        .await?
        .into_iter()
        .map(|highlight| highlight.id)
        .collect();
    let mut counts = Counts::default();
    let mut rows = Vec::new();

    for tour in tours {
        let created_at = timestamp(&tour.created_at)?;
        for highlight in &tour.highlights {
            if existing.contains(&highlight.id) {
                counts.skipped += 1;
                continue;
            }
            rows.push(values! {
                id: highlight.id,
                tour_id: tour.id,
                place: &highlight.place,
                description: &highlight.description,
                order: highlight.order,
                created_at: created_at,
                updated_at: created_at,
                deleted_at: optional_timestamp(&highlight.deleted_at)?,
            });
            counts.imported += 1;
            counts.deleted += usize::from(highlight.deleted_at.is_some());
        }
    }

    if !rows.is_empty() {
        db::table("highlights").insert(rows).await?;
    }

    Ok(counts)
}

pub(crate) async fn import_feedback(feedback: &[FeedbackRow]) -> laravel::Result<Counts> {
    let existing: HashSet<u64> = Feedback::query()
        .get()
        .await?
        .into_iter()
        .map(|feedback| feedback.id)
        .collect();
    let mut counts = Counts::default();
    let mut rows = Vec::new();

    for entry in feedback {
        if existing.contains(&entry.id) {
            counts.skipped += 1;
            continue;
        }
        let created_at = timestamp(&entry.created_at)?;
        rows.push(values! {
            id: entry.id,
            name: &entry.name,
            content: &entry.content,
            images: json!(entry.images),
            is_listed: entry.is_listed,
            created_at: created_at,
            updated_at: created_at,
            deleted_at: optional_timestamp(&entry.deleted_at)?,
        });
        counts.imported += 1;
        counts.deleted += usize::from(entry.deleted_at.is_some());
    }

    if !rows.is_empty() {
        db::table("feedback").insert(rows).await?;
    }

    Ok(counts)
}

/// Inserts the settings row unless one exists. Returns whether it was inserted.
pub(crate) async fn import_settings(settings: &SettingsRow) -> laravel::Result<bool> {
    if Setting::query().exists().await? {
        return Ok(false);
    }

    let now = laravel::now().timestamp();
    db::table("settings")
        .insert(values! {
            site_name: &settings.site_name,
            company_phone: &settings.company_phone,
            company_email: &settings.company_email,
            company_address: &settings.company_address,
            default_language: &settings.default_language,
            multi_language_enable: settings.multi_language_enable,
            facebook_enable: settings.facebook_enable,
            facebook_link: &settings.facebook_link,
            instagram_enable: settings.instagram_enable,
            instagram_link: &settings.instagram_link,
            whatsapp_enable: settings.whatsapp_enable,
            whatsapp_link: &settings.whatsapp_link,
            twitter_enable: settings.twitter_enable,
            twitter_link: &settings.twitter_link,
            tour_categories: json!(settings.tour_categories),
            default_tour_days: settings.default_tour_days,
            default_tour_nights: settings.default_tour_nights,
            default_tour_active: settings.default_tour_active,
            created_at: now,
            updated_at: now,
        })
        .await?;

    Ok(true)
}

/// Puts the sample bookings in, after the users, the tours and the departures they refer to. The ids of the sample's
/// packages, prices and users are looked up, never assumed. A guest takes the price of its row, and a payment the amount
/// that the rules give: the whole total, the deposit per guest of the settings at most the total, or what is left.
pub(crate) async fn import_bookings(bookings: &[BookingRow]) -> laravel::Result<()> {
    if bookings.is_empty() {
        return Ok(());
    }
    let missing = |what: &str, name: &str| {
        laravel::Error::msg(format!("content.json has a booking for {what} {name}, which it lacks"))
    };

    let tour_ids: HashMap<String, u64> = Tour::query()
        .get()
        .await?
        .into_iter()
        .map(|tour| (tour.slug, tour.id))
        .collect();
    let users: HashMap<String, u64> = crate::models::User::query()
        .get()
        .await?
        .into_iter()
        .map(|user| (user.email, user.id))
        .collect();
    let mut packages_of: HashMap<u64, Vec<u64>> = HashMap::new();
    for package in crate::models::Package::query()
        .order_by(crate::models::Package::id)
        .get()
        .await?
    {
        packages_of.entry(package.tour_id).or_default().push(package.id);
    }
    let mut prices_of: HashMap<u64, Vec<(u64, u32)>> = HashMap::new();
    for price in crate::models::PackagePrice::query()
        .order_by(crate::models::PackagePrice::id)
        .get()
        .await?
    {
        prices_of
            .entry(price.package_id)
            .or_default()
            .push((price.id, price.price_sen));
    }
    let per_guest = u64::from(Setting::current().await?.deposit_per_guest_sen);

    let now = laravel::now().timestamp();
    let (mut booking_rows, mut guest_rows, mut payment_rows) = (Vec::new(), Vec::new(), Vec::new());
    for (index, booking) in bookings.iter().enumerate() {
        let id = index as u64 + 1;
        let tour = tour_ids
            .get(&booking.tour)
            .ok_or_else(|| missing("the tour", &booking.tour))?;
        let package = packages_of
            .get(tour)
            .and_then(|packages| packages.get(booking.departure))
            .ok_or_else(|| missing("a departure of the tour", &booking.tour))?;
        let user = |email: &str| users.get(email).copied().ok_or_else(|| missing("the user", email));
        let made = now - (booking.made_days_ago * 86_400).seconds();
        booking_rows.push(values! {
            id: id,
            package_id: *package,
            customer_id: booking.customer.as_deref().map(user).transpose()?,
            made_by_id: user(&booking.made_by)?,
            contact_name: &booking.contact_name,
            contact_phone: &booking.contact_phone,
            notes: &booking.notes,
            created_at: made,
            updated_at: made,
            deleted_at: booking.deleted_days_ago.map(|days| now - (days * 86_400).seconds()),
        });

        let mut total = 0u64;
        for guest in &booking.guests {
            let (price_id, price_sen) = prices_of
                .get(package)
                .and_then(|prices| prices.get(guest.price))
                .copied()
                .ok_or_else(|| missing("a price of the departure", &booking.tour))?;
            total += u64::from(price_sen);
            guest_rows.push(values! {
                booking_id: id,
                package_price_id: price_id,
                name: &guest.name,
                price_sen: price_sen,
                created_at: made,
                updated_at: made,
            });
        }

        let mut paid = 0u64;
        for payment in &booking.payments {
            let amount = match payment.kind.as_str() {
                "full" => total,
                "deposit" => (per_guest * booking.guests.len() as u64).min(total),
                "balance" => total - paid,
                other => {
                    return Err(laravel::Error::msg(format!(
                        "content.json has a payment of the kind {other}"
                    )));
                }
            };
            paid += amount;
            let at = now - (payment.days_ago * 86_400).seconds();
            payment_rows.push(values! {
                booking_id: id,
                recorded_by_id: user(&booking.made_by)?,
                kind: &payment.kind,
                method: &payment.method,
                amount_sen: amount,
                card_last_four: &payment.card_last_four,
                paid_at: at,
                created_at: at,
                updated_at: at,
            });
        }
    }

    for (table, rows) in [
        ("bookings", booking_rows),
        ("booking_guests", guest_rows),
        ("payments", payment_rows),
    ] {
        if !rows.is_empty() {
            db::table(table).insert(rows).await?;
        }
    }

    Ok(())
}
