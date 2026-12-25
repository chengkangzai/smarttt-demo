use app::models::{Setting, Tour};
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_home_page_names_the_company(app: Application) {
    app.get("/").await.assert_ok().assert_see("Smart TT");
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
async fn the_home_page_lists_the_first_six_tours_and_no_more(app: Application) -> laravel::Result<()> {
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
        .assert_dont_see("Tour Hotel")
        .assert_see("href=\"/tours/search\"");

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
async fn tours_link_to_their_pages_with_their_photo(app: Application) -> laravel::Result<()> {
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
        .assert_see("alt=\"Photo of Tour Alpha\"");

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
        .assert_see_text("City, country or tour code");
}

#[laravel::test]
async fn the_home_page_has_a_feedback_form_that_works_without_javascript(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_see_text("Tell us how it went")
        .assert_see("action=\"/feedback\"")
        .assert_see("method=\"POST\"")
        .assert_see("name=\"_token\"")
        .assert_see("name=\"name\"")
        .assert_see("name=\"content\"")
        .assert_see_text("Send feedback");
}

#[laravel::test]
async fn the_header_and_footer_show_the_company_details(app: Application) -> laravel::Result<()> {
    Setting::factory()
        .state(|setting, _| {
            setting
                .site_name("Sunny Trips")
                .company_phone("+60 12 345")
                .company_email("hello@sunny.test")
                .company_address("1 Jalan Satu, Kuala Lumpur, Malaysia")
        })
        .create()
        .await?;

    app.get("/").await.assert_ok().assert_head().title("Sunny Trips");

    app.get("/")
        .await
        .assert_see_text("Sunny Trips")
        .assert_see_text("+60 12 345")
        .assert_see_text("hello@sunny.test")
        .assert_see_text("1 Jalan Satu, Kuala Lumpur, Malaysia")
        .assert_see("href=\"mailto:hello@sunny.test\"")
        .assert_see("href=\"tel:+6012345\"");

    Ok(())
}

#[laravel::test]
async fn sign_in_opens_the_admin_panel(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_see_html("<a href=\"/admin\"")
        .assert_see_text("Sign in");
}

#[laravel::test]
async fn the_footer_follows_only_the_switched_on_social_links(app: Application) -> laravel::Result<()> {
    Setting::factory()
        .state(|setting, _| {
            setting
                .instagram_enable(true)
                .instagram_link("https://instagram.test/smarttt")
                .twitter_enable(false)
                .twitter_link("https://twitter.test/smarttt")
        })
        .create()
        .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see("https://instagram.test/smarttt")
        .assert_dont_see("https://twitter.test/smarttt");

    Ok(())
}

#[laravel::test]
async fn without_social_links_the_footer_has_no_link_list(app: Application) {
    app.get("/").await.assert_ok().assert_dont_see("foot-links");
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
