use app::admin::resources::TourResource;
use app::models::{Highlight, Tour, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// The tour form as the browser sends it, with `highlights` as its list of highlight cards.
fn tour_form(tour: &Tour, highlights: Value) -> Value {
    json!({
        "name": tour.name,
        "slug": tour.slug,
        "tour_code": tour.tour_code,
        "category": tour.category,
        "days": tour.days,
        "nights": tour.nights,
        "is_active": true,
        "countries": ["Malaysia"],
        "thumbnail_path": tour.thumbnail_path,
        "itinerary_path": tour.itinerary_path,
        "live_highlights": highlights,
    })
}

async fn places(tour: &Tour) -> laravel::Result<Vec<String>> {
    let highlights = tour.visible_highlights().get().await?;

    Ok(highlights.into_iter().map(|highlight| highlight.place).collect())
}

struct Itinerary {
    tour: Tour,
    day_one: Highlight,
    day_two: Highlight,
    day_three: Highlight,
    removed_long_ago: Highlight,
}

async fn itinerary() -> laravel::Result<Itinerary> {
    let tour = create!(Tour::factory() {
        thumbnail_path: "tours/thumbnails/a.jpg".to_string(),
        itinerary_path: "tours/itineraries/a.pdf".to_string(),
    })
    .await?;
    let highlight = |place: &'static str, order: i32| create!(Highlight::factory() { tour: &tour, place, order });

    Ok(Itinerary {
        day_one: highlight("Batu Caves", 1).await?,
        day_two: highlight("Putrajaya", 2).await?,
        day_three: highlight("Genting", 3).await?,
        removed_long_ago: create!(Highlight::factory().deleted() { tour: &tour, place: "Old Stop", order: 4 }).await?,
        tour,
    })
}

#[laravel::test]
async fn highlights_are_reordered_edited_added_and_removed_in_the_tour_form(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let Itinerary {
        tour,
        day_one,
        day_two,
        day_three,
        removed_long_ago,
    } = itinerary().await?;

    // Genting first, Batu Caves renamed and second, Putrajaya removed, and a new stop last.
    let highlights = json!([
        {"id": day_three.id, "place": "Genting", "description": day_three.description},
        {"id": day_one.id, "place": "Batu Caves Temple", "description": day_one.description},
        {"place": "Bukit Bintang", "description": "Shopping and street food."},
    ]);
    app.halogen()
        .update_raw::<TourResource>(tour.id, tour_form(&tour, highlights))
        .acting_as(&admin)
        .await
        .assert_redirect_contains("/edit");

    assert_eq!(places(&tour).await?, ["Genting", "Batu Caves Temple", "Bukit Bintang"]);
    let saved = tour.visible_highlights().get().await?;
    assert_eq!(
        saved.iter().map(|highlight| highlight.order).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(saved[0].id, day_three.id, "a moved highlight keeps its row");
    assert_eq!(saved[1].id, day_one.id);
    assert!(
        Highlight::find(day_two.id).await?.is_none(),
        "a removed highlight is gone"
    );
    let old = Highlight::find_or_fail(removed_long_ago.id).await?;
    assert!(old.deleted_at.is_some(), "a highlight deleted before stays as it was");
    Ok(())
}

#[laravel::test]
async fn the_edit_page_offers_the_highlights_that_visitors_see_in_order(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let itinerary = itinerary().await?;

    let page = app
        .halogen()
        .edit::<TourResource>(itinerary.tour.id)
        .acting_as(&admin)
        .await
        .assert_halogen()
        .resource::<TourResource>();
    let places = ["Batu Caves", "Putrajaya", "Genting"];
    for (position, place) in places.iter().enumerate() {
        page.equals(&format!("record.live_highlights.{position}.place"), *place);
    }
    let listed = page
        .prop("record.live_highlights")
        .and_then(Value::as_array)
        .map(Vec::len);
    assert_eq!(listed, Some(3), "the highlight deleted before is not offered");
    Ok(())
}

#[laravel::test]
async fn a_highlight_needs_a_place_and_a_description(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let itinerary = itinerary().await?;

    for highlight in [
        json!({"place": "", "description": "Nice."}),
        json!({"place": "Melaka", "description": ""}),
        json!({"place": "x".repeat(256), "description": "Nice."}),
    ] {
        app.halogen()
            .update_raw::<TourResource>(itinerary.tour.id, tour_form(&itinerary.tour, json!([highlight])))
            .acting_as(&admin)
            .await
            .assert_unprocessable();
    }
    assert_eq!(places(&itinerary.tour).await?, ["Batu Caves", "Putrajaya", "Genting"]);
    Ok(())
}
