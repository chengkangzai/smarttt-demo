use app::admin::resources::TourResource;
use app::models::{Highlight, Setting, Tour, User};
use halogen::action::{DeleteBulkAction, RestoreBulkAction};
use halogen::table::SortDirection;
use halogen::testing::prelude::*;
use laravel::db::{self, Json};
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Map, Value};

type Props = Map<String, Value>;

fn names(categories: &[&str]) -> Json<Vec<String>> {
    Json(categories.iter().map(|name| name.to_string()).collect())
}

fn named<'a>(items: &'a Value, name: &str) -> &'a Value {
    items
        .as_array()
        .and_then(|items| items.iter().find(|item| item["name"] == name))
        .unwrap_or_else(|| panic!("no `{name}` in {items}"))
}

/// The ids of the listed tours, in the order the table shows them.
fn listed(props: &Props) -> Vec<u64> {
    props["records"]["data"]
        .as_array()
        .expect("the records")
        .iter()
        .filter_map(|record| record["id"].as_u64())
        .collect()
}

async fn tour_with(category: &str, days: u32, nights: u32) -> laravel::Result<Tour> {
    create!(Tour::factory() { category, days, nights }).await
}

#[laravel::test]
async fn the_list_shows_nights_and_the_category_as_a_badge_and_sorts_by_category_days_and_nights(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let europe = tour_with("Europe", 5, 4).await?;
    let asia = tour_with("Asia", 1, 3).await?;
    let local = tour_with("Local", 3, 0).await?;
    let panel = app.halogen();

    let page = panel.index::<TourResource>().acting_as(&admin).await.assert_halogen();
    let columns = &page.page().props["resource"]["table"]["columns"];
    assert_eq!(named(columns, "category")["badge"], true);
    for sortable in ["category", "days", "nights"] {
        assert_eq!(named(columns, sortable)["sortable"], true, "{sortable}");
    }
    named(columns, "nights");

    for (sorted, direction, expected) in [
        ("category", SortDirection::Asc, [asia.id, europe.id, local.id]),
        ("category", SortDirection::Desc, [local.id, europe.id, asia.id]),
        ("days", SortDirection::Asc, [asia.id, local.id, europe.id]),
        ("days", SortDirection::Desc, [europe.id, local.id, asia.id]),
        ("nights", SortDirection::Asc, [local.id, asia.id, europe.id]),
        ("nights", SortDirection::Desc, [europe.id, asia.id, local.id]),
    ] {
        let page = match sorted {
            "category" => app.halogen().sort(Tour::category, direction),
            "days" => app.halogen().sort(Tour::days, direction),
            _ => app.halogen().sort(Tour::nights, direction),
        }
        .index::<TourResource>()
        .acting_as(&admin)
        .await
        .assert_halogen();
        assert_eq!(listed(&page.page().props), expected, "{sorted}");
    }
    Ok(())
}

#[laravel::test]
async fn the_list_filters_by_category_and_by_the_day_a_tour_was_created(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    create!(Setting::factory() { tour_categories: names(&["Asia", "Local"]) }).await?;
    let asia = tour_with("Asia", 1, 0).await?;
    let local = tour_with("Local", 1, 0).await?;
    let old = tour_with("Local", 1, 0).await?;
    for (tour, day) in [
        (&asia, "2026-03-10 12:00:00"),
        (&local, "2026-03-20 12:00:00"),
        (&old, "2025-01-01 12:00:00"),
    ] {
        let id = tour.id;
        db::query!("UPDATE tours SET created_at = {day} WHERE id = {id}")
            .update()
            .await?;
    }
    let panel = app.halogen();

    let page = panel.index::<TourResource>().acting_as(&admin).await.assert_halogen();
    let filters = &page.page().props["resource"]["table"]["filters"];
    for name in ["category", "created_at", "is_active", "trashed"] {
        named(filters, name);
    }

    let offered = serde_json::to_string(&page.page().props).unwrap();
    assert!(
        offered.contains(r#""options":{"Asia":"Asia","Local":"Local"}"#),
        "{offered}"
    );

    for (filtered, expected) in [
        (app.halogen().filter(Tour::category, "Local"), vec![local.id, old.id]),
        (
            app.halogen().filter(Tour::created_at, "2026-03-01..2026-03-31"),
            vec![asia.id, local.id],
        ),
        (app.halogen().filter(Tour::created_at, "2026-03-15.."), vec![local.id]),
        (
            app.halogen().filter(Tour::created_at, "..2026-03-15"),
            vec![asia.id, old.id],
        ),
    ] {
        let page = filtered
            .index::<TourResource>()
            .acting_as(&admin)
            .await
            .assert_halogen();
        let mut ids = listed(&page.page().props);
        ids.sort();
        assert_eq!(ids, expected);
    }
    Ok(())
}

#[laravel::test]
async fn the_view_page_shows_every_field_the_photo_the_itinerary_link_and_the_highlights(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    storage::fake("public")?;
    let public = storage::disk("public")?;
    let tour = create!(Tour::factory() {
        name: "Penang Getaway",
        tour_code: "PNG_02",
        category: "Asia",
        days: 3,
        nights: 2,
        thumbnail_path: "tours/thumbnails/penang.jpg".to_string(),
        itinerary_path: "tours/itineraries/penang.pdf".to_string(),
        countries: Json(vec!["Malaysia".to_string(), "Thailand".to_string()]),
    })
    .await?;
    create!(Highlight::factory() { tour: &tour, place: "Batu Caves", description: "Limestone caves", order: 1 })
        .await?;
    create!(Highlight::factory().deleted() { tour: &tour, place: "Old Stop", order: 2 }).await?;
    let panel = app.halogen();

    let page = panel
        .show::<TourResource>(tour.id)
        .acting_as(&admin)
        .await
        .assert_halogen();
    let shown = serde_json::to_string(&page.page().props).unwrap();
    for text in [
        "Penang Getaway",
        "PNG_02",
        "Asia",
        "Malaysia",
        "Thailand",
        "Batu Caves",
        "Limestone caves",
        &public.url("tours/thumbnails/penang.jpg").await?,
        &public.url("tours/itineraries/penang.pdf").await?,
    ] {
        assert!(shown.contains(text), "the view page lacks {text}: {shown}");
    }
    assert!(!shown.contains("Old Stop"), "a deleted highlight shows: {shown}");
    let link = format!("href=\"{}\"", public.url("tours/itineraries/penang.pdf").await?);
    assert!(
        shown.replace("\\\"", "\"").contains(&link),
        "the itinerary is not a link: {shown}"
    );

    let view = page.resource::<TourResource>();
    view.assert_infolist_entry_exists(Tour::name)
        .assert_infolist_entry_exists(Tour::slug)
        .assert_infolist_entry_exists(Tour::tour_code)
        .assert_infolist_entry_exists(Tour::category)
        .assert_infolist_entry_exists(Tour::days)
        .assert_infolist_entry_exists(Tour::nights);
    view.assert_infolist_entry_exists(Tour::is_active)
        .assert_infolist_entry_exists(Tour::countries)
        .assert_infolist_entry_exists(Tour::thumbnail_path);

    let index = panel.index::<TourResource>().acting_as(&admin).await.assert_halogen();
    let row_actions = serde_json::to_string(&index.page().props["resource"]["table"]["recordActions"]).unwrap();
    assert!(row_actions.contains("\"view\""), "{row_actions}");
    Ok(())
}

#[laravel::test]
async fn several_tours_are_deleted_and_restored_at_once(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let first = tour_with("Asia", 1, 0).await?;
    let second = tour_with("Asia", 1, 0).await?;
    let untouched = tour_with("Asia", 1, 0).await?;
    let panel = app.halogen();

    let page = panel.index::<TourResource>().acting_as(&admin).await.assert_halogen();
    let toolbar = &page.page().props["resource"]["table"]["toolbarActions"];
    for name in ["delete", "restore"] {
        named(toolbar, name);
    }

    panel
        .call_bulk_action::<TourResource, DeleteBulkAction>([first.id, second.id], ())
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert!(Tour::find_or_fail(first.id).await?.deleted_at.is_some());
    assert!(Tour::find_or_fail(second.id).await?.deleted_at.is_some());
    assert!(Tour::find_or_fail(untouched.id).await?.deleted_at.is_none());
    assert_eq!(Tour::public().get().await?.len(), 1);

    panel
        .call_bulk_action::<TourResource, RestoreBulkAction>([first.id, second.id], ())
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert!(Tour::find_or_fail(first.id).await?.deleted_at.is_none());
    assert!(Tour::find_or_fail(second.id).await?.deleted_at.is_none());
    assert_eq!(Tour::public().get().await?.len(), 3);
    Ok(())
}

#[laravel::test]
async fn a_non_admin_cannot_view_or_bulk_change_tours(app: Application) -> laravel::Result<()> {
    let visitor = User::factory().create().await?;
    let tour = tour_with("Asia", 1, 0).await?;
    let panel = app.halogen();

    panel
        .show::<TourResource>(tour.id)
        .acting_as(&visitor)
        .await
        .assert_forbidden();
    panel
        .call_bulk_action::<TourResource, DeleteBulkAction>([tour.id], ())
        .acting_as(&visitor)
        .await
        .assert_forbidden();
    panel
        .call_bulk_action::<TourResource, RestoreBulkAction>([tour.id], ())
        .acting_as(&visitor)
        .await
        .assert_forbidden();
    assert!(Tour::find_or_fail(tour.id).await?.deleted_at.is_none());
    Ok(())
}
