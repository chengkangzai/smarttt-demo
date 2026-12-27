use app::models::{Highlight, Tour};
use laravel::testing::prelude::*;

async fn penang() -> laravel::Result<Tour> {
    Tour::factory()
        .state(|tour, _| {
            tour.name("Penang Escape")
                .slug("penang-escape")
                .tour_code("PNG_01")
                .days(3)
                .nights(2)
                .countries(vec!["Malaysia".to_string(), "Thailand".to_string()])
                .itinerary_path("tours/itineraries/penang-escape.pdf")
        })
        .create()
        .await
}

async fn add_highlight(
    tour: &Tour,
    place: &'static str,
    description: &'static str,
    order: i32,
) -> laravel::Result<Highlight> {
    Highlight::factory()
        .for_(Highlight::tour, tour)
        .state(move |highlight, _| highlight.place(place).description(description).order(order))
        .create()
        .await
}

#[laravel::test]
async fn a_tour_page_shows_the_tour_facts(app: Application) -> laravel::Result<()> {
    penang().await?;

    app.get("/tours/penang-escape")
        .await
        .assert_ok()
        .assert_see_text("Penang Escape")
        .assert_see_text("Malaysia")
        .assert_see_text("Thailand")
        .assert_see_text("Days 3")
        .assert_see_text("Nights 2")
        .assert_see_text("Tour Code PNG_01")
        .assert_see_text("Enquiry Now!");

    Ok(())
}

#[laravel::test]
async fn unknown_inactive_and_deleted_tours_are_not_found(app: Application) -> laravel::Result<()> {
    Tour::factory()
        .inactive()
        .state(|tour, _| tour.slug("hidden"))
        .create()
        .await?;
    Tour::factory()
        .deleted()
        .state(|tour, _| tour.slug("gone"))
        .create()
        .await?;

    app.get("/tours/no-such-tour").await.assert_not_found();
    app.get("/tours/hidden").await.assert_not_found();
    app.get("/tours/gone").await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_missing_tour_page_does_not_leak_details(app: Application) {
    app.get("/tours/no-such-tour")
        .await
        .assert_not_found()
        .assert_dont_see("no-such-tour");
}

#[laravel::test]
async fn highlights_follow_their_order_and_skip_deleted_ones(app: Application) -> laravel::Result<()> {
    let tour = penang().await?;
    add_highlight(&tour, "Third stop", "Eat laksa.", 3).await?;
    add_highlight(&tour, "First stop", "Climb the hill.", 1).await?;
    add_highlight(&tour, "Second stop", "Walk the old town.", 2).await?;
    Highlight::factory()
        .for_(Highlight::tour, &tour)
        .deleted()
        .state(|highlight, _| highlight.place("Cancelled stop").order(0))
        .create()
        .await?;

    app.get("/tours/penang-escape")
        .await
        .assert_ok()
        .assert_see_text_in_order(&["First stop", "Second stop", "Third stop"])
        .assert_dont_see("Cancelled stop");

    Ok(())
}

#[laravel::test]
async fn highlight_text_is_in_the_page_and_every_highlight_starts_closed(app: Application) -> laravel::Result<()> {
    let tour = penang().await?;
    add_highlight(&tour, "Penang Hill", "Take the funicular up.", 1).await?;
    add_highlight(&tour, "Kek Lok Si", "Visit the temple.", 2).await?;

    app.get("/tours/penang-escape")
        .await
        .assert_ok()
        .assert_see_text("Take the funicular up.")
        .assert_see_text("Visit the temple.")
        .assert_dont_see_html("<details open")
        .assert_dont_see_html("<details name=\"highlights\" open");

    Ok(())
}

#[laravel::test]
async fn the_itinerary_button_opens_the_pdf_in_a_new_tab(app: Application) -> laravel::Result<()> {
    penang().await?;

    app.get("/tours/penang-escape")
        .await
        .assert_ok()
        .assert_see_text("Download Itinerary")
        .assert_see("/storage/tours/itineraries/penang-escape.pdf\"")
        .assert_see("target=\"_blank\"")
        .assert_see("rel=\"noopener\"");

    Ok(())
}

#[laravel::test]
async fn the_thumbnail_is_the_tour_photo(app: Application) -> laravel::Result<()> {
    Tour::factory()
        .state(|tour, _| {
            tour.slug("with-photo")
                .thumbnail_path("tours/thumbnails/with-photo.jpg")
        })
        .create()
        .await?;

    app.get("/tours/with-photo")
        .await
        .assert_ok()
        .assert_see("/storage/tours/thumbnails/with-photo.jpg");

    Ok(())
}

#[laravel::test]
async fn tour_data_is_escaped(app: Application) -> laravel::Result<()> {
    let tour = Tour::factory()
        .state(|tour, _| {
            tour.name("<script>alert('tour')</script>")
                .slug("escaped")
                .countries(vec!["<b>Nowhere</b>".to_string()])
        })
        .create()
        .await?;
    add_highlight(
        &tour,
        "<script>alert('place')</script>",
        "<img src=x onerror=alert(1)>",
        1,
    )
    .await?;

    app.get("/tours/escaped")
        .await
        .assert_ok()
        .assert_dont_see_html("<script>alert('tour')</script>")
        .assert_dont_see_html("<script>alert('place')</script>")
        .assert_dont_see_html("<img src=x onerror=alert(1)>")
        .assert_dont_see_html("<b>Nowhere</b>")
        .assert_see("&lt;script&gt;alert(");

    Ok(())
}
