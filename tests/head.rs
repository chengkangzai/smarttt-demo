use app::models::{Setting, Tour};
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_home_page_is_titled_with_the_site_name(app: Application) -> laravel::Result<()> {
    Setting::factory()
        .state(|setting, _| setting.site_name("Ashween Travel"))
        .create()
        .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_head()
        .title("Ashween Travel")
        .meta("og:title", "Ashween Travel")
        .meta("og:site_name", "Ashween Travel")
        .meta("og:type", "website")
        .meta("og:locale", "en")
        .meta("twitter:card", "summary")
        .meta("twitter:title", "Ashween Travel")
        .has("canonical");

    Ok(())
}

#[laravel::test]
async fn a_tour_page_is_titled_with_the_tour_name(app: Application) -> laravel::Result<()> {
    Tour::factory()
        .state(|tour, _| tour.slug("penang-escape").name("Penang Escape"))
        .create()
        .await?;

    app.get("/tours/penang-escape")
        .await
        .assert_ok()
        .assert_head()
        .title("Penang Escape")
        .meta("og:title", "Penang Escape")
        .meta("twitter:title", "Penang Escape")
        .has("canonical");

    Ok(())
}

#[laravel::test]
async fn the_canonical_link_names_the_page_without_its_query(app: Application) {
    let page = app.get("/tours/search?q=penang").await;

    page.assert_ok()
        .assert_see("rel=\"canonical\" href=\"")
        .assert_see("/tours/search\"")
        .assert_dont_see("q=penang\"");
}

#[laravel::test]
async fn the_open_graph_language_follows_the_visitor(app: Application) {
    let switched = app.get("/locale/zh").await;

    app.get("/")
        .with_cookies_from(&switched)
        .await
        .assert_ok()
        .assert_head()
        .meta("og:locale", "zh");
}

#[laravel::test]
async fn robots_txt_blocks_only_the_admin_panel(app: Application) {
    app.get("/robots.txt")
        .await
        .assert_ok()
        .assert_see("User-agent: *")
        .assert_see("Disallow: /admin")
        .assert_dont_see("Disallow: /\n")
        .assert_dont_see("Bot");
}
