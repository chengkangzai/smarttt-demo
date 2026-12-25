//! Every public page and the panel say that the site is a demo, that changes are public and when it was last reset,
//! and ask search engines to stay away. Without `DEMO_MODE` none of it shows.

use app::demo::reset;
use app::models::Tour;
use laravel::storage;
use laravel::testing::prelude::*;

async fn last_reset_day() -> laravel::Result<String> {
    let at = reset::last_reset().await?.expect("a reset");

    Ok(at.to_string()[..10].to_string())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn each_public_page_says_so_in_the_visitors_language(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.get("/").await.assert_ok();
    let day = last_reset_day().await?;
    let slug = Tour::query().first().await?.unwrap().slug;

    for (locale, notice) in [
        (
            "en",
            "This is a demo. Changes you make are public. The sample content was last reset on",
        ),
        (
            "ms",
            "Ini ialah laman demo. Perubahan yang anda buat adalah terbuka kepada umum.",
        ),
        ("zh", "这是演示网站。你所做的更改是公开的。示例内容上次重置于"),
    ] {
        let switched = app.get(format!("/locale/{locale}")).await;

        for path in ["/".to_string(), "/tours/search".to_string(), format!("/tours/{slug}")] {
            app.get(&path)
                .with_cookies_from(&switched)
                .await
                .assert_ok()
                .assert_see_text(notice)
                .assert_see_text(&day);
        }
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn pages_and_the_panel_ask_search_engines_to_stay_away(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see("<meta name=\"robots\" content=\"noindex");
    app.get("/tours/search")
        .await
        .assert_ok()
        .assert_see("<meta name=\"robots\" content=\"noindex");
    app.get("/admin/login")
        .await
        .assert_ok()
        .assert_header("x-robots-tag", "noindex");

    Ok(())
}

#[laravel::test]
async fn without_demo_mode_nothing_of_it_shows(app: Application) -> laravel::Result<()> {
    app.get("/")
        .await
        .assert_ok()
        .assert_dont_see("demo")
        .assert_dont_see("noindex");
    app.get("/admin/login")
        .await
        .assert_ok()
        .assert_header_missing("x-robots-tag");

    let login = app.get("/admin/login").await;
    login.assert_ok();
    login
        .assert_dont_see("DemoSignIn")
        .assert_dont_see("/halogen/elements.js");

    Ok(())
}
