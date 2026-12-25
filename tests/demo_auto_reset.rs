//! The first page view 30 days or more after the last reset puts the sample content back, once, and nobody waits for it.

use app::models::{Feedback, Tour, User};
use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::storage;
use laravel::testing::prelude::*;

async fn resets() -> laravel::Result<u64> {
    db::table("demo_resets").count().await
}

async fn rename_a_tour() -> laravel::Result<()> {
    let mut tour = Tour::find_or_fail(1).await?;
    update!(tour {
        name: "Edited by a visitor"
    })
    .await?;

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_first_page_view_loads_the_sample_content(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    app.get("/").await.assert_ok().assert_see("Smart TT");

    assert_eq!(Tour::query().count().await?, 10);
    assert_eq!(resets().await?, 1);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_content_stays_for_29_days_and_comes_back_on_the_30th(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.get("/").await.assert_ok();
    rename_a_tour().await?;

    app.travel(29.days());
    app.get("/").await.assert_ok();
    assert_eq!(Tour::find_or_fail(1).await?.name, "Edited by a visitor");
    assert_eq!(resets().await?, 1);

    app.travel(1.days());
    app.get("/").await.assert_ok();
    assert_ne!(Tour::find_or_fail(1).await?.name, "Edited by a visitor");
    assert_eq!(resets().await?, 2);

    app.get("/").await.assert_ok();
    assert_eq!(resets().await?, 2);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn many_visitors_at_once_reset_it_once_and_all_get_their_page(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.get("/").await.assert_ok();
    rename_a_tour().await?;
    app.travel(31.days());

    let (a, b, c, d, e) = tokio::join!(
        app.get("/"),
        app.get("/tours/search"),
        app.get("/"),
        app.get("/tours/search"),
        app.get("/")
    );
    for response in [a, b, c, d, e] {
        response.assert_ok();
    }

    assert_eq!(resets().await?, 2);
    assert_ne!(Tour::find_or_fail(1).await?.name, "Edited by a visitor");

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_failed_reset_leaves_the_content_and_the_page_still_loads(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    // Content and no record of a reset: not a demo database, so the reset refuses.
    Feedback::factory().create().await?;
    User::factory().create().await?;

    app.get("/").await.assert_ok();

    assert_eq!(Tour::query().count().await?, 0);
    assert_eq!(Feedback::query().count().await?, 1);
    assert_eq!(resets().await?, 0);

    Ok(())
}

#[laravel::test]
async fn without_demo_mode_a_page_view_resets_nothing(app: Application) -> laravel::Result<()> {
    app.get("/").await.assert_ok();
    app.travel(60.days());
    app.get("/").await.assert_ok();

    assert_eq!(Tour::query().count().await?, 0);
    assert_eq!(resets().await?, 0);

    Ok(())
}
