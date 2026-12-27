//! The dashboard counts the departures in the next 30 days, for those who may see them.

use app::admin::dashboard::{AdminDashboard, Overview};
use app::models::{Package, Role, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, civil};

const LABEL: &str = "Departures in the next 30 days";

async fn stat(app: &Application, user: &User) -> Option<(serde_json::Value, Option<String>)> {
    let overview = app
        .halogen()
        .page::<AdminDashboard>()
        .acting_as(user)
        .await
        .assert_halogen()
        .widget_data::<Overview>()
        .await;

    overview
        .stats
        .iter()
        .find(|stat| stat.label == LABEL)
        .map(|stat| (stat.value.clone(), stat.url.clone()))
}

fn at(utc: &str) -> Timestamp {
    utc.parse().unwrap()
}

async fn leaving(day: civil::Date) -> laravel::Result<Package> {
    create!(Package::factory() { departs_on: day }).await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn it_counts_today_through_the_thirtieth_day_in_malaysia_and_only_what_is_on_sale(
    app: Application,
) -> laravel::Result<()> {
    // 00:30 on 10 January in Malaysia, still 9 January by the server's UTC clock.
    app.travel_to(at("2031-01-09T16:30:00Z"));
    let manager = User::factory().role(Role::Manager).create().await?;
    leaving(civil::date(2031, 1, 9)).await?;
    for (month, day) in [(1, 10), (1, 11), (1, 25), (2, 9)] {
        leaving(civil::date(2031, month, day)).await?;
    }
    leaving(civil::date(2031, 2, 10)).await?;
    create!(Package::factory().inactive() { departs_on: civil::date(2031, 1, 20) }).await?;
    Package::factory().deleted().create().await?;

    let (count, url) = stat(&app, &manager).await.expect("the stat");
    assert_eq!(count, 4, "10, 11, 25 January, and 9 February is day 30");
    let url = url.expect("a link");
    app.get(&url).acting_as(&manager).await.assert_ok();

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn everyone_but_a_customer_sees_it(app: Application) -> laravel::Result<()> {
    for role in [Role::SuperAdmin, Role::Manager, Role::Staff, Role::Customer] {
        let user = User::factory().role(role).create().await?;

        assert_eq!(stat(&app, &user).await.is_some(), role != Role::Customer, "{role:?}");
    }

    Ok(())
}

#[laravel::test]
async fn without_the_switch_the_dashboard_is_as_it_was(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    leaving(laravel::time::today()).await?;

    assert!(stat(&app, &admin).await.is_none());

    Ok(())
}
