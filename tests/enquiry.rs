use app::models::{Setting, Tour};
use laravel::testing::prelude::*;

async fn tour() -> laravel::Result<Tour> {
    Tour::factory()
        .state(|tour, _| tour.slug("penang-escape").name("Penang Escape"))
        .create()
        .await
}

#[laravel::test]
async fn the_pop_up_lists_only_the_switched_on_links(app: Application) -> laravel::Result<()> {
    tour().await?;
    Setting::factory()
        .state(|setting, _| {
            setting
                .whatsapp_enable(true)
                .whatsapp_link("https://wa.me/60123")
                .facebook_enable(true)
                .facebook_link("https://facebook.test/smarttt")
                .instagram_enable(false)
                .instagram_link("https://instagram.test/smarttt")
                .twitter_enable(false)
                .twitter_link("https://twitter.test/smarttt")
        })
        .create()
        .await?;

    app.get("/tours/penang-escape")
        .await
        .assert_ok()
        .assert_see_text("Thank you for your interest in our tours!")
        .assert_see_text("Send us a message on any of these and we will reply as soon as we can.")
        .assert_see_text("WhatsApp")
        .assert_see_text("Facebook")
        .assert_see("href=\"https://wa.me/60123\"")
        .assert_see("href=\"https://facebook.test/smarttt\"")
        .assert_dont_see_text("Instagram")
        .assert_dont_see_text("Twitter")
        .assert_dont_see("instagram.test")
        .assert_dont_see("twitter.test");

    Ok(())
}

#[laravel::test]
async fn the_pop_up_has_no_links_when_nothing_is_switched_on(app: Application) -> laravel::Result<()> {
    tour().await?;

    app.get("/tours/penang-escape")
        .await
        .assert_ok()
        .assert_see_text("Thank you for your interest in our tours!")
        .assert_dont_see_text("WhatsApp")
        .assert_dont_see_text("Facebook");

    Ok(())
}

#[laravel::test]
async fn the_pop_up_is_a_dialog_the_button_opens_and_a_link_reaches_without_javascript(
    app: Application,
) -> laravel::Result<()> {
    tour().await?;

    app.get("/tours/penang-escape")
        .await
        .assert_ok()
        .assert_see("id=\"enquiry\"")
        .assert_see("role=\"dialog\"")
        .assert_see("aria-modal=\"true\"")
        .assert_see("aria-labelledby=\"enquiry-title\"")
        .assert_see("id=\"enquiry-title\"")
        .assert_see("href=\"#enquiry\"")
        .assert_see("data-modal-open=\"enquiry\"")
        .assert_see("aria-expanded=\"false\"")
        .assert_see("data-modal-backdrop")
        .assert_see("data-modal-close");

    Ok(())
}

#[laravel::test]
async fn the_pop_up_closes_with_a_link_when_javascript_is_off(app: Application) -> laravel::Result<()> {
    tour().await?;

    app.get("/tours/penang-escape")
        .await
        .assert_ok()
        .assert_see_html("<a href=\"#\" data-modal-close");

    Ok(())
}

#[laravel::test]
async fn public_pages_have_no_inline_handlers_and_no_third_party_requests(app: Application) -> laravel::Result<()> {
    tour().await?;

    for path in ["/", "/tours/search", "/tours/penang-escape"] {
        let response = app.get(path).await;
        response
            .assert_ok()
            .assert_dont_see("onclick")
            .assert_dont_see("onload")
            .assert_dont_see("cdn.")
            .assert_dont_see("ui-avatars")
            .assert_dont_see("placeholder.com")
            .assert_dont_see("src=\"http")
            .assert_dont_see("src=\"//");
    }

    Ok(())
}

#[laravel::test]
async fn the_pop_up_close_link_is_translated(app: Application) -> laravel::Result<()> {
    tour().await?;

    app.get("/tours/penang-escape")
        .await
        .assert_ok()
        .assert_see_text("Close");
    app.get("/tours/penang-escape")
        .with_session(serde_json::json!({ "locale": "ms" }))
        .await
        .assert_see_text("Tutup")
        .assert_dont_see_text("Close");
    app.get("/tours/penang-escape")
        .with_session(serde_json::json!({ "locale": "zh" }))
        .await
        .assert_see_text("关闭")
        .assert_dont_see_text("Close");

    Ok(())
}
