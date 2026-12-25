//! One query decides what an open departure is: an active package of a public tour that leaves today or later in
//! Malaysia, with an active price. "Today" is Malaysia's date, whatever the server's clock says.

use app::models::{Package, PackagePrice, Tour};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, civil};

async fn open_ids() -> laravel::Result<Vec<u64>> {
    Ok(Package::open()
        .get()
        .await?
        .into_iter()
        .map(|package| package.id)
        .collect())
}

/// A package of `tour` leaving on `day` with one active price.
async fn departure(tour: &Tour, day: civil::Date) -> laravel::Result<Package> {
    let package = create!(Package::factory() { tour, departs_on: day }).await?;
    create!(PackagePrice::factory() { package: &package }).await?;

    Ok(package)
}

fn at(utc: &str) -> Timestamp {
    utc.parse().unwrap()
}

#[laravel::test]
async fn an_open_departure_is_active_has_an_active_price_and_belongs_to_a_public_tour(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(at("2027-01-10T04:00:00Z"));
    let (tour, day) = (Tour::factory().create().await?, civil::date(2027, 2, 1));
    let open = departure(&tour, day).await?;

    let inactive = create!(Package::factory().inactive() { tour: &tour, departs_on: day }).await?;
    create!(PackagePrice::factory() { package: &inactive }).await?;
    let deleted = create!(Package::factory().deleted() { tour: &tour, departs_on: day }).await?;
    create!(PackagePrice::factory() { package: &deleted }).await?;
    let no_price = create!(Package::factory() { tour: &tour, departs_on: day }).await?;
    let only_hidden_prices = create!(Package::factory() { tour: &tour, departs_on: day }).await?;
    create!(PackagePrice::factory().inactive() { package: &only_hidden_prices }).await?;
    create!(PackagePrice::factory().deleted() { package: &only_hidden_prices }).await?;
    let hidden_tour = Tour::factory().inactive().create().await?;
    departure(&hidden_tour, day).await?;
    let gone_tour = Tour::factory().deleted().create().await?;
    departure(&gone_tour, day).await?;

    assert_eq!(open_ids().await?, [open.id]);
    assert!(!open_ids().await?.contains(&no_price.id));

    // One active price among inactive ones is enough.
    create!(PackagePrice::factory() { package: &only_hidden_prices }).await?;
    assert_eq!(open_ids().await?, [open.id, only_hidden_prices.id]);

    Ok(())
}

#[laravel::test]
async fn the_soonest_departure_comes_first(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2027-01-10T04:00:00Z"));
    let tour = Tour::factory().create().await?;
    let later = departure(&tour, civil::date(2027, 3, 1)).await?;
    let sooner = departure(&tour, civil::date(2027, 2, 1)).await?;
    let same_day = departure(&tour, civil::date(2027, 2, 1)).await?;

    assert_eq!(open_ids().await?, [sooner.id, same_day.id, later.id]);

    Ok(())
}

#[laravel::test]
async fn today_is_malaysias_date_one_minute_before_and_after_its_midnight(app: Application) -> laravel::Result<()> {
    let tour = Tour::factory().create().await?;
    let new_years_eve = departure(&tour, civil::date(2026, 12, 31)).await?;
    let new_year = departure(&tour, civil::date(2027, 1, 1)).await?;

    // 23:59 on 31 December in Malaysia is 15:59 UTC, still the same day in both places.
    app.travel_to(at("2026-12-31T15:59:00Z"));
    assert_eq!(Package::today(), civil::date(2026, 12, 31));
    assert_eq!(open_ids().await?, [new_years_eve.id, new_year.id]);

    // 00:01 on 1 January in Malaysia is 16:01 UTC on 31 December: it is still the 31st by the server's own clock.
    app.travel_to(at("2026-12-31T16:01:00Z"));
    assert_eq!(laravel::time::today(), civil::date(2026, 12, 31));
    assert_eq!(Package::today(), civil::date(2027, 1, 1));
    assert_eq!(open_ids().await?, [new_year.id]);

    Ok(())
}
