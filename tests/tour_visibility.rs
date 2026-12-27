//! A customer sees the active tours that are not deleted, and no other, however they ask.

use app::admin::resources::{HighlightResource, TourResource};
use app::models::{Highlight, Role, Tour, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;

struct Tours {
    active: Tour,
    inactive: Tour,
    deleted: Tour,
}

async fn tours() -> laravel::Result<Tours> {
    Ok(Tours {
        active: create!(Tour::factory() { name: "Penang Getaway" }).await?,
        inactive: create!(Tour::factory().inactive() { name: "Resting Tour" }).await?,
        deleted: create!(Tour::factory().deleted() { name: "Gone Tour" }).await?,
    })
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_list_of_a_customer_holds_only_the_active_tours(app: Application) -> laravel::Result<()> {
    let tours = tours().await?;
    let customer = User::factory().role(Role::Customer).create().await?;

    app.halogen()
        .index::<TourResource>()
        .acting_as(&customer)
        .await
        .assert_halogen()
        .assert_can_see_table_records([&tours.active.id])
        .assert_can_not_see_table_records([&tours.inactive.id, &tours.deleted.id]);
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_search_or_a_filter_does_not_bring_back_what_a_customer_may_not_see(app: Application) -> laravel::Result<()> {
    let tours = tours().await?;
    let customer = User::factory().role(Role::Customer).create().await?;

    for name in ["Resting Tour", "Gone Tour"] {
        app.halogen()
            .search(name)
            .index::<TourResource>()
            .acting_as(&customer)
            .await
            .assert_halogen()
            .has_count("records.data", 0);
    }
    app.halogen()
        .filter(Tour::is_active, false)
        .index::<TourResource>()
        .acting_as(&customer)
        .await
        .assert_halogen()
        .has_count("records.data", 0);
    for (trashed, expected) in [("0", 0), ("1", 1)] {
        app.halogen()
            .filter_named("trashed", trashed)
            .index::<TourResource>()
            .acting_as(&customer)
            .await
            .assert_halogen()
            .has_count("records.data", expected);
    }

    let staff = User::factory().role(Role::Staff).create().await?;
    app.halogen()
        .filter_named("trashed", "1")
        .index::<TourResource>()
        .acting_as(&staff)
        .await
        .assert_halogen()
        .assert_can_see_table_records([&tours.active.id, &tours.inactive.id, &tours.deleted.id]);
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_guessed_id_is_not_found_for_a_customer(app: Application) -> laravel::Result<()> {
    let tours = tours().await?;
    let customer = User::factory().role(Role::Customer).create().await?;

    for tour in [&tours.inactive, &tours.deleted] {
        app.halogen()
            .show::<TourResource>(tour.id)
            .acting_as(&customer)
            .await
            .assert_not_found();
    }
    app.halogen()
        .show::<TourResource>(tours.active.id)
        .acting_as(&customer)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_highlights_of_a_tour_a_customer_may_not_see_stay_hidden_too(app: Application) -> laravel::Result<()> {
    let tours = tours().await?;
    let shown = create!(Highlight::factory() { tour_id: tours.active.id }).await?;
    let hidden = create!(Highlight::factory() { tour_id: tours.inactive.id }).await?;
    let deleted = create!(Highlight::factory().deleted() { tour_id: tours.active.id }).await?;
    let customer = User::factory().role(Role::Customer).create().await?;

    app.halogen()
        .index::<HighlightResource>()
        .acting_as(&customer)
        .await
        .assert_halogen()
        .assert_can_see_table_records([&shown.id])
        .assert_can_not_see_table_records([&hidden.id, &deleted.id]);
    app.halogen()
        .show::<HighlightResource>(hidden.id)
        .acting_as(&customer)
        .await
        .assert_not_found();
    Ok(())
}
