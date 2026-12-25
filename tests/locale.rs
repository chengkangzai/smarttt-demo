use app::models::Setting;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_language_is_remembered_for_the_next_page(app: Application) {
    let switched = app.get("/locale/zh").from("/").await;
    switched.assert_redirect_back();

    app.get("/")
        .with_cookies_from(&switched)
        .await
        .assert_ok()
        .assert_see_text("已经知道想去哪里？")
        .assert_dont_see_text("Know where you want to go?");
}

#[laravel::test]
async fn each_language_shows_its_own_wording(app: Application) {
    for (locale, keyword) in [
        ("ms", "Sudah tahu hendak ke mana?"),
        ("zh", "已经知道想去哪里？"),
        ("en", "Know where you want to go?"),
    ] {
        let switched = app.get(format!("/locale/{locale}")).await;

        app.get("/")
            .with_cookies_from(&switched)
            .await
            .assert_ok()
            .assert_see_text(keyword)
            .assert_see(&format!("<html lang=\"{locale}\">"));
    }
}

#[laravel::test]
async fn the_choice_also_applies_to_tour_and_search_pages(app: Application) {
    let switched = app.get("/locale/ms").await;

    app.get("/tours/search")
        .with_cookies_from(&switched)
        .await
        .assert_ok()
        .assert_see_text("Cari lawatan");
}

#[laravel::test]
async fn an_unsupported_language_is_not_found(app: Application) {
    app.get("/locale/fr").await.assert_not_found();
    app.get("/locale/..").await.assert_not_found();

    let attempt = app.get("/locale/fr").await;
    app.get("/")
        .with_cookies_from(&attempt)
        .await
        .assert_ok()
        .assert_see_text("Know where you want to go?");
}

#[laravel::test]
async fn going_back_stays_on_this_site(app: Application) {
    let response = app.get("/locale/zh").from("https://evil.example/phish").await;

    response.assert_redirect();
    let location = response.header("location").unwrap_or_default().to_string();
    assert!(!location.contains("evil.example"), "redirected to {location}");
}

#[laravel::test]
async fn going_back_returns_to_the_page_the_visitor_came_from(app: Application) {
    app.get("/locale/ms")
        .from("/tours/search?q=penang")
        .await
        .assert_redirect_back();
}

#[laravel::test]
async fn the_default_language_comes_from_the_settings(app: Application) -> laravel::Result<()> {
    Setting::factory()
        .state(|setting, _| setting.default_language("ms"))
        .create()
        .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see_text("Sudah tahu hendak ke mana?");

    Ok(())
}

#[laravel::test]
async fn the_language_menu_lists_three_languages(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_see_text("English")
        .assert_see_text("简体中文")
        .assert_see_text("Bahasa Malaysia")
        .assert_see("href=\"/locale/ms\"");
}

#[laravel::test]
async fn the_language_menu_is_hidden_when_multiple_languages_are_off(app: Application) -> laravel::Result<()> {
    Setting::factory()
        .state(|setting, _| setting.multi_language_enable(false))
        .create()
        .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_dont_see("/locale/")
        .assert_dont_see_text("Bahasa Malaysia");

    Ok(())
}
