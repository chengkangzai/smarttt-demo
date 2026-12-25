use app::models::{Highlight, Tour};
use laravel::storage;
use laravel::testing::prelude::*;

async fn tour(
    name: &'static str,
    code: &'static str,
    category: &'static str,
    country: &'static str,
) -> laravel::Result<Tour> {
    Tour::factory()
        .state(move |tour, _| {
            tour.name(name)
                .slug(name.to_lowercase().replace(' ', "-"))
                .tour_code(code)
                .category(category)
                .countries(vec![country.to_string()])
        })
        .create()
        .await
}

async fn highlight(tour: &Tour, place: &'static str, description: &'static str) -> laravel::Result<Highlight> {
    Highlight::factory()
        .for_(Highlight::tour, tour)
        .state(move |highlight, _| highlight.place(place).description(description))
        .create()
        .await
}

async fn catalogue() -> laravel::Result<()> {
    let penang = tour("Penang Escape", "DEMO_PENANG", "1", "Malaysia").await?;
    highlight(&penang, "Penang Hill", "Take the funicular.").await?;
    let phuket = tour("Phuket Beach", "PHK_02", "2", "Thailand").await?;
    highlight(&phuket, "Patong", "Watch the sunset.").await?;
    tour("Hanoi Food Walk", "HAN_03", "2", "Vietnam").await?;

    Ok(())
}

#[laravel::test]
async fn an_empty_search_lists_every_active_tour(app: Application) -> laravel::Result<()> {
    catalogue().await?;
    Tour::factory()
        .inactive()
        .state(|tour, _| tour.name("Quiet Tour"))
        .create()
        .await?;
    Tour::factory()
        .deleted()
        .state(|tour, _| tour.name("Removed Tour"))
        .create()
        .await?;

    app.get("/tours/search")
        .await
        .assert_ok()
        .assert_see("Penang Escape")
        .assert_see("Phuket Beach")
        .assert_see("Hanoi Food Walk")
        .assert_dont_see("Quiet Tour")
        .assert_dont_see("Removed Tour")
        .assert_see_text("DEMO_PENANG")
        .assert_see_text("Malaysia")
        .assert_dont_see("No tours match");

    Ok(())
}

#[laravel::test]
async fn search_matches_the_tour_name_ignoring_case(app: Application) -> laravel::Result<()> {
    catalogue().await?;

    app.get("/tours/search?q=PENANG")
        .await
        .assert_ok()
        .assert_see("Penang Escape")
        .assert_dont_see("Phuket Beach");

    Ok(())
}

#[laravel::test]
async fn search_matches_the_tour_code(app: Application) -> laravel::Result<()> {
    catalogue().await?;

    app.get("/tours/search?q=phk_")
        .await
        .assert_ok()
        .assert_see("Phuket Beach")
        .assert_dont_see("Penang Escape");

    Ok(())
}

#[laravel::test]
async fn search_matches_the_category(app: Application) -> laravel::Result<()> {
    Tour::factory()
        .state(|tour, _| tour.name("Island Hop").category("Beaches"))
        .create()
        .await?;
    tour("Hanoi Food Walk", "HAN_03", "Food", "Vietnam").await?;

    app.get("/tours/search?q=beaches")
        .await
        .assert_ok()
        .assert_see("Island Hop")
        .assert_dont_see("Hanoi Food Walk");

    Ok(())
}

#[laravel::test]
async fn search_matches_highlight_places_and_text(app: Application) -> laravel::Result<()> {
    catalogue().await?;

    app.get("/tours/search?q=patong")
        .await
        .assert_ok()
        .assert_see("Phuket Beach")
        .assert_dont_see("Penang Escape");

    app.get("/tours/search?q=funicular")
        .await
        .assert_ok()
        .assert_see("Penang Escape")
        .assert_dont_see("Phuket Beach");

    Ok(())
}

#[laravel::test]
async fn search_ignores_deleted_highlights(app: Application) -> laravel::Result<()> {
    let tour = tour("Penang Escape", "DEMO_PENANG", "1", "Malaysia").await?;
    Highlight::factory()
        .for_(Highlight::tour, &tour)
        .deleted()
        .state(|highlight, _| highlight.place("Secret Cove"))
        .create()
        .await?;

    app.get("/tours/search?q=secret+cove")
        .await
        .assert_ok()
        .assert_see_text("No tours match")
        .assert_dont_see("Penang Escape");

    Ok(())
}

#[laravel::test]
async fn search_matches_country_names_ignoring_case(app: Application) -> laravel::Result<()> {
    catalogue().await?;

    app.get("/tours/search?q=thailand")
        .await
        .assert_ok()
        .assert_see("Phuket Beach")
        .assert_dont_see("Penang Escape");

    Ok(())
}

#[laravel::test]
async fn a_search_without_matches_says_so(app: Application) -> laravel::Result<()> {
    catalogue().await?;

    app.get("/tours/search?q=zzzz")
        .await
        .assert_ok()
        .assert_see_text("No tours match")
        .assert_dont_see("Show more tours");

    Ok(())
}

#[laravel::test]
async fn percent_and_underscore_match_only_themselves(app: Application) -> laravel::Result<()> {
    catalogue().await?;
    tour("Half Price", "50%_OFF", "1", "Malaysia").await?;

    app.get("/tours/search?q=%25")
        .await
        .assert_ok()
        .assert_see("Half Price")
        .assert_dont_see("Penang Escape");

    app.get("/tours/search?q=_O")
        .await
        .assert_ok()
        .assert_see("Half Price")
        .assert_dont_see("Penang Escape")
        .assert_dont_see("Hanoi Food Walk");

    app.get("/tours/search?q=%25_O")
        .await
        .assert_ok()
        .assert_see("Half Price")
        .assert_dont_see("Penang Escape");

    Ok(())
}

#[laravel::test]
async fn the_query_stays_in_the_box_and_is_escaped(app: Application) {
    app.get("/tours/search?q=%3Cscript%3Ealert(1)%3C%2Fscript%3E")
        .await
        .assert_ok()
        .assert_dont_see_html("<script>alert(1)</script>")
        .assert_see("value=\"&lt;script&gt;alert(1)&lt;/script&gt;\"");

    app.get("/tours/search?q=penang")
        .await
        .assert_ok()
        .assert_see("value=\"penang\"");
}

#[laravel::test]
async fn the_category_filter_is_exact_and_combines_with_the_keyword(app: Application) -> laravel::Result<()> {
    catalogue().await?;

    app.get("/tours/search?category=2")
        .await
        .assert_ok()
        .assert_see("Phuket Beach")
        .assert_see("Hanoi Food Walk")
        .assert_dont_see("Penang Escape");

    app.get("/tours/search?category=2&q=hanoi")
        .await
        .assert_ok()
        .assert_see("Hanoi Food Walk")
        .assert_dont_see("Phuket Beach");

    app.get("/tours/search?category=")
        .await
        .assert_ok()
        .assert_see("Penang Escape");

    Ok(())
}

#[laravel::test]
async fn the_category_select_lists_each_category_once_and_keeps_the_choice(app: Application) -> laravel::Result<()> {
    catalogue().await?;

    app.get("/tours/search?category=2")
        .await
        .assert_ok()
        .assert_see_html("<option value=\"1\">1</option>")
        .assert_see_html("<option value=\"2\" selected>2</option>")
        .assert_see_text("All");

    Ok(())
}

#[laravel::test]
async fn the_category_select_shows_category_names_and_filters_by_name(app: Application) -> laravel::Result<()> {
    tour("Hanoi Food Walk", "HAN_03", "Asia", "Vietnam").await?;
    tour("Penang Escape", "DEMO_PENANG", "Southeast Asia", "Malaysia").await?;

    app.get("/tours/search?category=Asia")
        .await
        .assert_ok()
        .assert_see_html("<option value=\"Asia\" selected>Asia</option>")
        .assert_see_html("<option value=\"Southeast Asia\">Southeast Asia</option>")
        .assert_see_text("Hanoi Food Walk")
        .assert_dont_see("Penang Escape");

    Ok(())
}

#[laravel::test]
async fn results_come_six_at_a_time_with_a_show_more_link(app: Application) -> laravel::Result<()> {
    for name in [
        "Tour A", "Tour B", "Tour C", "Tour D", "Tour E", "Tour F", "Tour G", "Tour H",
    ] {
        tour(name, "CODE", "1", "Malaysia").await?;
    }

    app.get("/tours/search?q=tour&category=1")
        .await
        .assert_ok()
        .assert_see("Tour F")
        .assert_dont_see("Tour G")
        .assert_see_text("Show more tours")
        .assert_see("href=\"/tours/search?q=tour&amp;category=1&amp;limit=12\"");

    app.get("/tours/search?q=tour&category=1&limit=12")
        .await
        .assert_ok()
        .assert_see("Tour H")
        .assert_dont_see("Show more tours");

    Ok(())
}

#[laravel::test]
async fn exactly_six_results_need_no_show_more_link(app: Application) -> laravel::Result<()> {
    for name in ["Tour A", "Tour B", "Tour C", "Tour D", "Tour E", "Tour F"] {
        tour(name, "CODE", "1", "Malaysia").await?;
    }

    app.get("/tours/search")
        .await
        .assert_ok()
        .assert_see("Tour F")
        .assert_dont_see("Show more tours");

    Ok(())
}

#[laravel::test]
async fn results_link_to_their_tour_pages_with_the_photo(app: Application) -> laravel::Result<()> {
    Tour::factory()
        .state(|tour, _| {
            tour.name("Penang Escape")
                .slug("penang-escape")
                .thumbnail_path("tours/thumbnails/penang-escape.jpg")
        })
        .create()
        .await?;

    app.get("/tours/search")
        .await
        .assert_ok()
        .assert_see("href=\"/tours/penang-escape\"")
        .assert_see("/storage/tours/thumbnails/penang-escape.jpg")
        .assert_see("alt=\"Photo of Penang Escape\"");

    Ok(())
}

#[laravel::test]
async fn the_search_page_is_titled_search(app: Application) {
    app.get("/tours/search").await.assert_ok().assert_head().title("Search");
}

#[laravel::test]
async fn a_garbage_limit_falls_back_to_six(app: Application) -> laravel::Result<()> {
    catalogue().await?;

    app.get("/tours/search?limit=abc")
        .await
        .assert_ok()
        .assert_see("Penang Escape");
    app.get("/tours/search?limit=-5")
        .await
        .assert_ok()
        .assert_see("Penang Escape");

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_category_select_shows_the_names_of_the_sample_categories(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();

    app.get("/tours/search")
        .await
        .assert_ok()
        .assert_see_html("<option value=\"Asia\">Asia</option>")
        .assert_see_html("<option value=\"Southeast Asia\">Southeast Asia</option>")
        .assert_see_html("<option value=\"Europe\">Europe</option>")
        .assert_dont_see_html("<option value=\"0\"")
        .assert_dont_see_html("<option value=\"3\"");

    Ok(())
}
