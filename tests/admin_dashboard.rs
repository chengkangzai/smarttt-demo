use app::admin::dashboard::{AdminDashboard, Overview};
use app::models::{Feedback, Tour, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn the_dashboard_counts_active_tours_all_tours_and_feedback_waiting_for_approval(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let panel = app.halogen();

    let empty = panel
        .page::<AdminDashboard>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .widget_data::<Overview>()
        .await;
    let counts: Vec<_> = empty.stats.iter().map(|stat| stat.value.clone()).collect();
    assert_eq!(
        counts,
        [json!(0), json!(0), json!(0), json!(0), json!(0), json!("RM 0")]
    );

    Tour::factory().count(2).create().await?;
    Tour::factory().inactive().create().await?;
    Tour::factory().deleted().create().await?;
    Feedback::factory().count(2).create().await?;
    Feedback::factory().approved().create().await?;
    Feedback::factory().deleted().create().await?;

    let overview = panel
        .page::<AdminDashboard>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .widget_data::<Overview>()
        .await;
    let counts: Vec<_> = overview.stats.iter().map(|stat| stat.value.clone()).collect();
    assert_eq!(
        counts,
        [json!(2), json!(3), json!(2), json!(0), json!(0), json!("RM 0")]
    );
    let labels: Vec<_> = overview.stats.iter().map(|stat| stat.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Active tours",
            "All tours",
            "Feedback waiting for approval",
            "Departures in the next 30 days",
            "Bookings with a balance to pay",
            "Received this month",
        ]
    );
    Ok(())
}

#[laravel::test]
async fn each_stat_links_to_its_list(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    create!(Tour::factory() { name: "Running Tour" }).await?;
    create!(Tour::factory().inactive() { name: "Resting Tour" }).await?;
    create!(Feedback::factory() { content: "Waiting words" }).await?;
    create!(Feedback::factory().approved() { content: "Listed words" }).await?;

    let overview = app
        .halogen()
        .page::<AdminDashboard>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .widget_data::<Overview>()
        .await;
    let urls: Vec<String> = overview
        .stats
        .iter()
        .take(3)
        .map(|stat| stat.url.clone().expect("a link"))
        .collect();

    app.get(&urls[0])
        .acting_as(&admin)
        .await
        .assert_see("Running Tour")
        .assert_dont_see("Resting Tour");
    app.get(&urls[1])
        .acting_as(&admin)
        .await
        .assert_see("Running Tour")
        .assert_see("Resting Tour");
    app.get(&urls[2])
        .acting_as(&admin)
        .await
        .assert_see("Waiting words")
        .assert_dont_see("Listed words");
    Ok(())
}

#[laravel::test]
async fn a_non_admin_cannot_open_the_dashboard(app: Application) -> laravel::Result<()> {
    let visitor = User::factory().create().await?;

    app.halogen()
        .page::<AdminDashboard>()
        .acting_as(&visitor)
        .await
        .assert_forbidden();
    Ok(())
}
