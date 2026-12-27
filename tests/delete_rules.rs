//! A tour that has packages can't be deleted, and nor can a flight that a package uses. The rules hold for one record,
//! for several at once and for a request that skips the screen, and each says what to do instead.

use app::admin::resources::{FlightResource, PackageResource, TourResource};
use app::models::{Flight, Package, PackageFlight, Role, Tour, User};
use halogen::action::{DeleteAction, DeleteBulkAction};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;

async fn manager() -> laravel::Result<User> {
    User::factory().role(Role::Manager).create().await
}

/// What the panel tells the user after `response`: the next page, which carries the toast of the refusal.
async fn said_after(app: &Application, user: &User, response: &laravel::testing::TestResponse) -> String {
    app.get("/admin/tours")
        .with_cookies_from(response)
        .acting_as(user)
        .await
        .text()
}

async fn deleted(tour: &Tour) -> laravel::Result<bool> {
    Ok(Tour::find_or_fail(tour.id).await?.deleted_at.is_some())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_tour_with_packages_stays_and_the_message_says_to_make_it_inactive(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let tour = Tour::factory().create().await?;
    Package::factory().create().await?;
    create!(Package::factory() { tour: &tour }).await?;

    let response = app
        .halogen()
        .call_action::<TourResource, DeleteAction>(tour.id, ())
        .acting_as(&manager)
        .await;

    assert!(!deleted(&tour).await?);
    let said = said_after(&app, &manager, &response).await;
    assert!(
        said.contains("This tour has packages, so it can't be deleted. Make it inactive instead."),
        "{said}"
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_tour_with_packages_in_the_trash_only_can_go(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let tour = Tour::factory().create().await?;
    create!(Package::factory().deleted() { tour: &tour }).await?;

    app.halogen()
        .call_action::<TourResource, DeleteAction>(tour.id, ())
        .acting_as(&manager)
        .await;

    assert!(deleted(&tour).await?);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn several_tours_at_once_lose_the_ones_without_packages_and_keep_the_others(
    app: Application,
) -> laravel::Result<()> {
    let manager = manager().await?;
    let (free, busy, also_free) = (
        Tour::factory().create().await?,
        Tour::factory().create().await?,
        Tour::factory().create().await?,
    );
    create!(Package::factory() { tour: &busy }).await?;

    let response = app
        .halogen()
        .call_bulk_action::<TourResource, DeleteBulkAction>([free.id, busy.id, also_free.id], ())
        .acting_as(&manager)
        .await;
    let said = said_after(&app, &manager, &response).await;
    assert!(said.contains("Make it inactive instead."), "{said}");

    assert_eq!(
        (deleted(&free).await?, deleted(&busy).await?, deleted(&also_free).await?),
        (true, false, true)
    );
    // The screen still offers Delete on the tour that has packages, so that a click says why it stays.
    let page = app
        .halogen()
        .index::<TourResource>()
        .acting_as(&manager)
        .await
        .assert_halogen();
    let offered = &page.page().props["recordActions"][busy.id.to_string()];
    assert!(offered.get("delete").is_some(), "{offered}");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_package_going_to_the_trash_frees_its_tour(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let tour = Tour::factory().create().await?;
    let package = create!(Package::factory() { tour: &tour }).await?;

    app.halogen()
        .call_action::<PackageResource, DeleteAction>(package.id, ())
        .acting_as(&manager)
        .await;
    app.halogen()
        .call_action::<TourResource, DeleteAction>(tour.id, ())
        .acting_as(&manager)
        .await;

    assert!(deleted(&tour).await?);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_flight_that_a_package_uses_stays(app: Application) -> laravel::Result<()> {
    let manager = manager().await?;
    let (used, trashed_use, free) = (
        Flight::factory().create().await?,
        Flight::factory().create().await?,
        Flight::factory().create().await?,
    );
    create!(PackageFlight::factory() { flight: &used }).await?;
    let in_the_trash = Package::factory().deleted().create().await?;
    create!(PackageFlight::factory() { package: &in_the_trash, flight: &trashed_use }).await?;
    let gone = |flight: &Flight| {
        let id = flight.id;
        async move { Ok::<_, laravel::Error>(Flight::find_or_fail(id).await?.deleted_at.is_some()) }
    };

    let response = app
        .halogen()
        .call_action::<FlightResource, DeleteAction>(used.id, ())
        .acting_as(&manager)
        .await;
    assert!(!gone(&used).await?);
    let said = said_after(&app, &manager, &response).await;
    assert!(said.contains("A package uses this flight"), "{said}");
    let page = app
        .halogen()
        .index::<FlightResource>()
        .acting_as(&manager)
        .await
        .assert_halogen();
    let offered = &page.page().props["recordActions"][used.id.to_string()];
    assert!(
        offered.get("delete").is_some(),
        "Delete stays on a flight in use, so that a click says why: {offered}"
    );

    app.halogen()
        .call_action::<FlightResource, DeleteAction>(trashed_use.id, ())
        .acting_as(&manager)
        .await;
    assert!(
        !gone(&trashed_use).await?,
        "a package in the trash can come back, and needs its flights"
    );

    app.halogen()
        .call_bulk_action::<FlightResource, DeleteBulkAction>([used.id, trashed_use.id, free.id], ())
        .acting_as(&manager)
        .await;
    assert_eq!(
        (gone(&used).await?, gone(&trashed_use).await?, gone(&free).await?),
        (false, false, true)
    );

    Ok(())
}

#[laravel::test]
async fn without_the_switch_a_tour_goes_to_the_trash_as_before(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let tour = Tour::factory().create().await?;
    // Rows that no page of Ashween reads or writes, and which its tours' deletion doesn't ask about.
    create!(Package::factory() { tour: &tour }).await?;

    app.halogen()
        .call_action::<TourResource, DeleteAction>(tour.id, ())
        .acting_as(&admin)
        .await;

    assert!(deleted(&tour).await?);

    Ok(())
}
