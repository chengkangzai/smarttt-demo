//! The packages and flights rows of the permission table, walked one cell at a time: each role, each action, by the
//! screen and by a direct request. A request that a role may not make is made all the same, because a hidden button
//! protects nothing. Each list of four answers is for Super Admin, Manager, Staff and Customer, in that order.

use std::future::Future;

use app::admin::resources::{FlightResource, PackageFlightResource, PackagePriceResource, PackageResource};
use app::models::{Flight, Package, PackagePrice, Role, User};
use halogen::action::{DeleteAction, DeleteBulkAction, RestoreAction, RestoreBulkAction};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

const ROLES: [Role; 4] = [Role::SuperAdmin, Role::Manager, Role::Staff, Role::Customer];

async fn walk<F>(what: &str, expected: [bool; 4], check: impl Fn(User) -> F) -> laravel::Result<()>
where
    F: Future<Output = laravel::Result<bool>>,
{
    for (role, expected) in ROLES.into_iter().zip(expected) {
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

/// A save that holds nothing valid is turned back with a 422 once past the refusal.
fn went_through(response: TestResponse) -> bool {
    match response.status().as_u16() {
        422 => true,
        302 | 403 | 404 => false,
        other => panic!("expected a validation error or a refusal, got {other}"),
    }
}

/// A package a customer may see, with a price.
async fn open_package() -> laravel::Result<Package> {
    let package = Package::factory().create().await?;
    create!(PackagePrice::factory() { package: &package }).await?;

    Ok(package)
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn packages(app: Application) -> laravel::Result<()> {
    let panel = || app.halogen();
    let open = open_package().await?;
    let inactive = Package::factory().inactive().create().await?;
    create!(PackagePrice::factory() { package: &inactive }).await?;
    let deleted = Package::factory().deleted().create().await?;
    create!(PackagePrice::factory() { package: &deleted }).await?;

    walk("list the packages", [true, true, true, true], |user| async move {
        Ok(opened(panel().index::<PackageResource>().acting_as(&user).await))
    })
    .await?;
    walk("view an open package", [true, true, true, true], |user| async move {
        Ok(opened(panel().show::<PackageResource>(open.id).acting_as(&user).await))
    })
    .await?;
    walk(
        "view an inactive package",
        [true, true, true, false],
        |user| async move {
            Ok(opened(
                panel().show::<PackageResource>(inactive.id).acting_as(&user).await,
            ))
        },
    )
    .await?;
    walk("view a deleted package", [true, true, true, false], |user| async move {
        Ok(opened(
            panel().show::<PackageResource>(deleted.id).acting_as(&user).await,
        ))
    })
    .await?;
    walk("open the create form", [true, true, true, false], |user| async move {
        Ok(opened(panel().create::<PackageResource>().acting_as(&user).await))
    })
    .await?;
    walk("create a package", [true, true, true, false], |user| async move {
        let response = panel().store_raw::<PackageResource>(json!({})).acting_as(&user).await;
        Ok(went_through(response))
    })
    .await?;
    walk("open the edit form", [true, true, true, false], |user| async move {
        Ok(opened(panel().edit::<PackageResource>(open.id).acting_as(&user).await))
    })
    .await?;
    walk("edit a package", [true, true, true, false], |user| async move {
        let response = panel()
            .update_raw::<PackageResource>(open.id, json!({"departs_on": ""}))
            .acting_as(&user)
            .await;
        Ok(went_through(response))
    })
    .await?;
    walk("delete a package", [true, true, true, false], |user| async move {
        let package = open_package().await?;
        panel()
            .call_action::<PackageResource, DeleteAction>(package.id, ())
            .acting_as(&user)
            .await;
        Ok(Package::find_or_fail(package.id).await?.deleted_at.is_some())
    })
    .await?;
    walk("restore a package", [true, true, true, false], |user| async move {
        let package = Package::factory().deleted().create().await?;
        panel()
            .call_action::<PackageResource, RestoreAction>(package.id, ())
            .acting_as(&user)
            .await;
        Ok(Package::find_or_fail(package.id).await?.deleted_at.is_none())
    })
    .await?;
    walk(
        "delete several packages",
        [true, true, true, false],
        |user| async move {
            let package = open_package().await?;
            panel()
                .call_bulk_action::<PackageResource, DeleteBulkAction>([package.id], ())
                .acting_as(&user)
                .await;
            Ok(Package::find_or_fail(package.id).await?.deleted_at.is_some())
        },
    )
    .await?;
    walk(
        "restore several packages",
        [true, true, true, false],
        |user| async move {
            let package = Package::factory().deleted().create().await?;
            panel()
                .call_bulk_action::<PackageResource, RestoreBulkAction>([package.id], ())
                .acting_as(&user)
                .await;
            Ok(Package::find_or_fail(package.id).await?.deleted_at.is_none())
        },
    )
    .await?;

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn prices_follow_the_packages_and_the_flights_of_a_package_follow_the_flights(
    app: Application,
) -> laravel::Result<()> {
    let panel = || app.halogen();
    let package = open_package().await?;
    let price = PackagePrice::query()
        .filter(PackagePrice::package_id.eq(package.id))
        .first()
        .await?
        .unwrap();

    walk("list the prices", [true, true, true, true], |user| async move {
        Ok(opened(panel().index::<PackagePriceResource>().acting_as(&user).await))
    })
    .await?;
    walk("view a price", [true, true, true, true], |user| async move {
        Ok(opened(
            panel().show::<PackagePriceResource>(price.id).acting_as(&user).await,
        ))
    })
    .await?;
    walk("create a price", [true, true, true, false], |user| async move {
        let response = panel()
            .store_raw::<PackagePriceResource>(json!({}))
            .acting_as(&user)
            .await;
        Ok(went_through(response))
    })
    .await?;
    walk("edit a price", [true, true, true, false], |user| async move {
        let response = panel()
            .update_raw::<PackagePriceResource>(price.id, json!({"name": ""}))
            .acting_as(&user)
            .await;
        Ok(went_through(response))
    })
    .await?;
    walk(
        "list the flights of packages",
        [true, true, true, false],
        |user| async move { Ok(opened(panel().index::<PackageFlightResource>().acting_as(&user).await)) },
    )
    .await?;
    walk(
        "create a flight of a package",
        [true, true, true, false],
        |user| async move {
            let response = panel()
                .store_raw::<PackageFlightResource>(json!({}))
                .acting_as(&user)
                .await;
            Ok(went_through(response))
        },
    )
    .await?;

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn flights(app: Application) -> laravel::Result<()> {
    let panel = || app.halogen();
    let flight = Flight::factory().create().await?;
    let deleted = Flight::factory().deleted().create().await?;

    walk("list the flights", [true, true, true, false], |user| async move {
        Ok(opened(panel().index::<FlightResource>().acting_as(&user).await))
    })
    .await?;
    walk("view a flight", [true, true, true, false], |user| async move {
        Ok(opened(panel().show::<FlightResource>(flight.id).acting_as(&user).await))
    })
    .await?;
    walk("view a deleted flight", [true, true, true, false], |user| async move {
        Ok(opened(
            panel().show::<FlightResource>(deleted.id).acting_as(&user).await,
        ))
    })
    .await?;
    walk("open the create form", [true, true, true, false], |user| async move {
        Ok(opened(panel().create::<FlightResource>().acting_as(&user).await))
    })
    .await?;
    walk("create a flight", [true, true, true, false], |user| async move {
        let response = panel().store_raw::<FlightResource>(json!({})).acting_as(&user).await;
        Ok(went_through(response))
    })
    .await?;
    walk("open the edit form", [true, true, true, false], |user| async move {
        Ok(opened(panel().edit::<FlightResource>(flight.id).acting_as(&user).await))
    })
    .await?;
    walk("edit a flight", [true, true, true, false], |user| async move {
        let response = panel()
            .update_raw::<FlightResource>(flight.id, json!({"number": ""}))
            .acting_as(&user)
            .await;
        Ok(went_through(response))
    })
    .await?;
    walk("delete a flight", [true, true, true, false], |user| async move {
        let flight = Flight::factory().create().await?;
        panel()
            .call_action::<FlightResource, DeleteAction>(flight.id, ())
            .acting_as(&user)
            .await;
        Ok(Flight::find_or_fail(flight.id).await?.deleted_at.is_some())
    })
    .await?;
    walk("restore a flight", [true, true, true, false], |user| async move {
        let flight = Flight::factory().deleted().create().await?;
        panel()
            .call_action::<FlightResource, RestoreAction>(flight.id, ())
            .acting_as(&user)
            .await;
        Ok(Flight::find_or_fail(flight.id).await?.deleted_at.is_none())
    })
    .await?;
    walk("delete several flights", [true, true, true, false], |user| async move {
        let flight = Flight::factory().create().await?;
        panel()
            .call_bulk_action::<FlightResource, DeleteBulkAction>([flight.id], ())
            .acting_as(&user)
            .await;
        Ok(Flight::find_or_fail(flight.id).await?.deleted_at.is_some())
    })
    .await?;
    walk(
        "restore several flights",
        [true, true, true, false],
        |user| async move {
            let flight = Flight::factory().deleted().create().await?;
            panel()
                .call_bulk_action::<FlightResource, RestoreBulkAction>([flight.id], ())
                .acting_as(&user)
                .await;
            Ok(Flight::find_or_fail(flight.id).await?.deleted_at.is_none())
        },
    )
    .await?;

    Ok(())
}

#[laravel::test]
async fn without_the_switch_the_screens_do_not_exist_even_for_a_super_admin(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let package = Package::factory().create().await?;
    let flight = Flight::factory().create().await?;

    for response in [
        app.halogen().index::<PackageResource>().acting_as(&admin).await,
        app.halogen()
            .show::<PackageResource>(package.id)
            .acting_as(&admin)
            .await,
        app.halogen().create::<PackageResource>().acting_as(&admin).await,
        app.halogen().index::<FlightResource>().acting_as(&admin).await,
        app.halogen().show::<FlightResource>(flight.id).acting_as(&admin).await,
        app.halogen().index::<PackagePriceResource>().acting_as(&admin).await,
        app.halogen().index::<PackageFlightResource>().acting_as(&admin).await,
    ] {
        assert!(!opened(response));
    }
    app.halogen()
        .call_action::<PackageResource, DeleteAction>(package.id, ())
        .acting_as(&admin)
        .await;
    assert!(Package::find_or_fail(package.id).await?.deleted_at.is_none());

    Ok(())
}
