//! `demo:reset` empties the activity log, and the reset itself writes no entries.

use app::models::{ActivityEntry, Role, User};
use laravel::prelude::*;
use laravel::storage;
use laravel::testing::prelude::*;

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_reset_empties_the_log_and_writes_nothing_of_its_own(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();
    assert_eq!(
        ActivityEntry::query().count().await?,
        0,
        "the first reset writes nothing"
    );

    app.post("/demo/sign-in/manager").await.assert_redirect_to("/admin");
    let manager = User::query()
        .filter(User::role.eq(Role::Manager))
        .first()
        .await?
        .expect("the manager");
    app.get("/admin/activity").acting_as(&manager).await.assert_ok();
    assert!(
        ActivityEntry::query().count().await? > 0,
        "a visitor's sign-in is logged"
    );

    app.command("demo:reset").await.assert_successful();

    assert_eq!(ActivityEntry::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_monthly_reset_on_a_page_view_empties_the_log_too(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.get("/").await.assert_ok();
    app.post("/demo/sign-in/staff").await.assert_redirect_to("/admin");
    assert!(ActivityEntry::query().count().await? > 0);

    app.travel(30.days());
    app.get("/").await.assert_ok();

    assert_eq!(ActivityEntry::query().count().await?, 0);

    Ok(())
}
