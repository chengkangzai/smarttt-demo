//! Who reads the activity log: the page, its menu item and each record's history, with every address behind them.
//! Super Admin and Manager do. Staff, Customers and guests are refused, though what they do is logged.

use std::future::Future;

use app::admin::dashboard::AdminDashboard;
use app::admin::resources::{
    BookingResource, FeedbackResource, FlightResource, PackageResource, TourResource, UserResource,
};
use app::models::{Booking, Feedback, Flight, Package, Role, Tour, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

const ROLES: [Role; 4] = [Role::SuperAdmin, Role::Manager, Role::Staff, Role::Customer];
const READERS: [bool; 4] = [true, true, false, false];

async fn walk<F>(what: &str, check: impl Fn(User) -> F) -> laravel::Result<()>
where
    F: Future<Output = laravel::Result<bool>>,
{
    for (role, expected) in ROLES.into_iter().zip(READERS) {
        let user = User::factory().role(role).create().await?;
        assert_eq!(check(user).await?, expected, "{what}, as {role:?}");
    }

    Ok(())
}

fn opened(response: TestResponse) -> bool {
    match response.status().as_u16() {
        200 => true,
        403 | 404 => false,
        other => panic!("expected a page or a refusal, got {other}"),
    }
}

/// Whether a record's page carries its history. A page that does not open carries none.
fn has_history(response: TestResponse) -> bool {
    response.status().as_u16() == 200
        && response
            .assert_halogen()
            .prop("hasActivity")
            .is_some_and(|shown| shown == &serde_json::json!(true))
}

fn labels(response: TestResponse) -> Vec<String> {
    let page = response.assert_halogen();
    page.prop("panel.navigation")
        .and_then(|groups| groups.as_array())
        .into_iter()
        .flatten()
        .flat_map(|group| group["items"].as_array().cloned().unwrap_or_default())
        .filter_map(|item| item["label"].as_str().map(str::to_owned))
        .collect()
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_activity_page_opens_for_super_admin_and_manager_only(app: Application) -> laravel::Result<()> {
    walk("the Activity page", |user| {
        let app = app.clone();
        async move { Ok(opened(app.get("/admin/activity").acting_as(&user).await)) }
    })
    .await?;

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn every_address_behind_the_activity_page_is_refused_alike(app: Application) -> laravel::Result<()> {
    for address in [
        "/admin/activity?page=2",
        "/admin/activity?search=tours",
        "/admin/activity?sort=created_at&direction=asc",
        "/admin/activity?filters[resource]=tours",
        "/admin/activity?actor=1",
    ] {
        walk(address, |user| {
            let app = app.clone();
            async move { Ok(opened(app.get(address).acting_as(&user).await)) }
        })
        .await?;
    }

    let guest = app.get("/admin/activity").await;
    assert_eq!(guest.status().as_u16(), 302, "a guest is sent to sign in");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_menu_lists_activity_after_users_for_super_admin_and_manager_only(app: Application) -> laravel::Result<()> {
    for (role, expected) in ROLES.into_iter().zip(READERS) {
        let user = User::factory().role(role).create().await?;
        let menu = labels(app.halogen().page::<AdminDashboard>().acting_as(&user).await);
        let users = menu.iter().position(|label| label == "Users");
        let activity = menu.iter().position(|label| label == "Activity");
        assert_eq!(activity.is_some(), expected, "{role:?}: {menu:?}");
        if let (Some(users), Some(activity)) = (users, activity) {
            assert!(activity > users, "{role:?}: {menu:?}");
        }
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_records_history_shows_to_super_admin_and_manager_only(app: Application) -> laravel::Result<()> {
    let tour = Tour::factory().create().await?;
    let package = Package::factory().create().await?;
    let flight = Flight::factory().create().await?;
    let booking = Booking::factory().create().await?;
    let feedback = Feedback::factory().create().await?;
    let someone = User::factory().role(Role::Staff).create().await?;
    let panel = || app.halogen();

    walk("a tour's history", |user| async move {
        Ok(has_history(
            panel().show::<TourResource>(tour.id).acting_as(&user).await,
        ))
    })
    .await?;
    walk("a package's history", |user| async move {
        Ok(has_history(
            panel().show::<PackageResource>(package.id).acting_as(&user).await,
        ))
    })
    .await?;
    walk("a flight's history", |user| async move {
        Ok(has_history(
            panel().show::<FlightResource>(flight.id).acting_as(&user).await,
        ))
    })
    .await?;
    walk("a booking's history", |user| async move {
        Ok(has_history(
            panel().show::<BookingResource>(booking.id).acting_as(&user).await,
        ))
    })
    .await?;
    walk("feedback's history", |user| async move {
        Ok(has_history(
            panel().show::<FeedbackResource>(feedback.id).acting_as(&user).await,
        ))
    })
    .await?;
    walk("a user's history", |user| async move {
        Ok(has_history(
            panel().show::<UserResource>(someone.id).acting_as(&user).await,
        ))
    })
    .await?;

    assert!(!has_history(panel().show::<TourResource>(tour.id).await));

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_customer_with_a_booking_of_their_own_gets_no_history(app: Application) -> laravel::Result<()> {
    let customer = User::factory().role(Role::Customer).create().await?;
    let booking = create!(Booking::factory() { customer_id: customer.id }).await?;

    let response = app
        .halogen()
        .show::<BookingResource>(booking.id)
        .acting_as(&customer)
        .await;
    assert_eq!(response.status().as_u16(), 200);
    assert!(!has_history(response));

    Ok(())
}
