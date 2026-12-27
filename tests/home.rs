use app::models::{Setting, Tour};
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_home_page_names_the_company(app: Application) {
    app.get("/").await.assert_ok().assert_see("Ashween Travel");
}

#[laravel::test]
async fn an_unknown_page_is_not_found(app: Application) {
    app.get("/no-such-page").await.assert_not_found();
}

#[laravel::test]
async fn the_health_check_answers(app: Application) {
    app.get("/up").await.assert_ok();
}

async fn tours_named(names: &[&'static str]) -> laravel::Result<()> {
    for &name in names {
        Tour::factory()
            .state(move |tour, _| tour.name(name).slug(name.to_lowercase().replace(' ', "-")))
            .create()
            .await?;
    }

    Ok(())
}

const EIGHT: [&str; 8] = [
    "Tour Alpha",
    "Tour Bravo",
    "Tour Charlie",
    "Tour Delta",
    "Tour Echo",
    "Tour Foxtrot",
    "Tour Golf",
    "Tour Hotel",
];

#[laravel::test]
async fn featured_tours_start_with_the_first_six_and_can_page_on(app: Application) -> laravel::Result<()> {
    tours_named(&EIGHT).await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see_text_in_order(&[
            "Tour Alpha",
            "Tour Bravo",
            "Tour Charlie",
            "Tour Delta",
            "Tour Echo",
            "Tour Foxtrot",
        ])
        .assert_dont_see("Tour Golf")
        .assert_see("href=\"/?tours=12\"");

    app.get("/?tours=12")
        .await
        .assert_ok()
        .assert_see("Tour Golf")
        .assert_see("Tour Hotel")
        .assert_dont_see("tours=18")
        .assert_dont_see("tours=12");

    Ok(())
}

#[laravel::test]
async fn featured_paging_ends_when_nothing_is_left(app: Application) -> laravel::Result<()> {
    tours_named(&EIGHT[..6]).await?;

    app.get("/").await.assert_ok().assert_dont_see("tours=12");

    Ok(())
}

#[laravel::test]
async fn featured_tours_skip_inactive_and_deleted_tours(app: Application) -> laravel::Result<()> {
    tours_named(&["Tour Alpha"]).await?;
    Tour::factory()
        .inactive()
        .state(|tour, _| tour.name("Tour Quiet"))
        .create()
        .await?;
    Tour::factory()
        .deleted()
        .state(|tour, _| tour.name("Tour Removed"))
        .create()
        .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see("Tour Alpha")
        .assert_dont_see("Tour Quiet")
        .assert_dont_see("Tour Removed");

    Ok(())
}

#[laravel::test]
async fn featured_tours_link_to_their_pages_with_their_photo(app: Application) -> laravel::Result<()> {
    Tour::factory()
        .state(|tour, _| {
            tour.name("Tour Alpha")
                .slug("tour-alpha")
                .thumbnail_path("tours/thumbnails/tour-alpha.jpg")
        })
        .create()
        .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see("href=\"/tours/tour-alpha\"")
        .assert_see("/storage/tours/thumbnails/tour-alpha.jpg")
        .assert_see("alt=\"Image of Tour Alpha\"");

    Ok(())
}

#[laravel::test]
async fn the_hero_uses_a_photo_of_an_active_tour(app: Application) -> laravel::Result<()> {
    Tour::factory()
        .state(|tour, _| tour.thumbnail_path("tours/thumbnails/shown.jpg"))
        .create()
        .await?;
    Tour::factory()
        .inactive()
        .state(|tour, _| tour.thumbnail_path("tours/thumbnails/hidden.jpg"))
        .create()
        .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see("background-image: url('")
        .assert_see_html("/storage/tours/thumbnails/shown.jpg');\"")
        .assert_dont_see("hidden.jpg");

    Ok(())
}

#[laravel::test]
async fn the_search_box_sends_its_keyword_to_the_search_page(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_see("action=\"/tours/search\"")
        .assert_see("method=\"GET\"")
        .assert_see("name=\"q\"")
        .assert_see_text("Keyword")
        .assert_see_text("Powered by");
}

#[laravel::test]
async fn the_home_page_has_the_three_selling_points_with_the_old_wording(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_see_text("Robust Planning")
        .assert_see_text("Dont know where to go ?")
        .assert_see_text("No Hidden Cost")
        .assert_see_text("Wallet Friendly")
        .assert_see_text("Why book with us?")
        .assert_see_text("Payment is powered by stripe, recognise internationally");
}

#[laravel::test]
async fn the_home_page_has_a_feedback_form_that_works_without_javascript(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_see_text("Send Us Your Feedback")
        .assert_see("action=\"/feedback\"")
        .assert_see("method=\"POST\"")
        .assert_see("enctype=\"multipart/form-data\"")
        .assert_see("name=\"_token\"")
        .assert_see("name=\"name\"")
        .assert_see("name=\"content\"")
        .assert_see("name=\"images[]\"")
        .assert_see_text("Send Feedback");
}

#[laravel::test]
async fn the_header_and_footer_show_the_company_details(app: Application) -> laravel::Result<()> {
    Setting::factory()
        .state(|setting, _| {
            setting
                .site_name("Sunny Trips")
                .company_phone("+60 12 345")
                .company_email("hello@sunny.test")
                .company_address("1 Jalan Satu,Kuala Lumpur,Malaysia")
        })
        .create()
        .await?;

    app.get("/").await.assert_ok().assert_head().title("Sunny Trips");

    app.get("/")
        .await
        .assert_see_text("Sunny Trips")
        .assert_see_text("+60 12 345")
        .assert_see_text("hello@sunny.test")
        .assert_see_html("1 Jalan Satu, <br>Kuala Lumpur, <br>Malaysia")
        .assert_see_text("Quick Links")
        .assert_see_text("Search Tours")
        .assert_see("href=\"/tours/search\"")
        .assert_see_text("Power by SmartTT");

    Ok(())
}

#[laravel::test]
async fn login_and_register_both_open_the_admin_panel(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_see_html("<a href=\"/admin\"")
        .assert_see_text("Login")
        .assert_see_text("Register");
}

#[laravel::test]
async fn the_footer_names_a_random_tour_to_visit(app: Application) -> laravel::Result<()> {
    app.get("/").await.assert_ok().assert_dont_see_text("Feeling Lucky");

    tours_named(&["Tour Alpha"]).await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see_text("Feeling Lucky")
        .assert_see("href=\"/tours/tour-alpha\"");

    Ok(())
}

#[laravel::test]
async fn the_footer_follows_only_the_switched_on_social_links(app: Application) -> laravel::Result<()> {
    Setting::factory()
        .state(|setting, _| {
            setting
                .instagram_enable(true)
                .instagram_link("https://instagram.test/ashween")
                .twitter_enable(false)
                .twitter_link("https://twitter.test/ashween")
        })
        .create()
        .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see_text("Follow Us On")
        .assert_see("https://instagram.test/ashween")
        .assert_dont_see("https://twitter.test/ashween");

    Ok(())
}

#[laravel::test]
async fn without_social_links_the_follow_us_column_is_hidden(app: Application) {
    app.get("/").await.assert_ok().assert_dont_see_text("Follow Us On");
}

#[laravel::test]
async fn site_text_from_settings_and_tours_is_escaped(app: Application) -> laravel::Result<()> {
    Setting::factory()
        .state(|setting, _| setting.site_name("<script>alert('site')</script>"))
        .create()
        .await?;
    tours_named(&["Tour <b>Bold</b>"]).await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_dont_see_html("<script>alert('site')</script>")
        .assert_dont_see_html("<b>Bold</b>");

    Ok(())
}
