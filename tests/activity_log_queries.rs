//! The Activity page and a record's history run as many queries for 1 entry as for 6, whoever wrote them and whichever
//! record they are about.

use std::sync::{Arc, Mutex};

use app::models::{ActivityEntry, Role, Tour, User};
use halogen::activity_log::NewActivity;
use halogen::events::{FieldChange, Origin};
use halogen::store::ActivityLogStore;
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// Writes one entry: `actor` changed the record `key` of `resource`.
async fn entry(actor: &User, resource: &str, key: u64) -> laravel::Result<()> {
    ActivityEntry::record(NewActivity {
        user: json!(actor.id),
        origin: Origin::Panel,
        panel: "/admin".to_owned(),
        resource: Some(resource.to_owned()),
        record_key: Some(key.to_string()),
        record_title: None,
        event: "updated".to_owned(),
        batch: None,
        tenant: None,
        changes: vec![FieldChange {
            labels: Default::default(),
            field: "name".to_owned(),
            label: None,
            old: Value::String("Before".into()),
            new: Value::String(format!("After {key}")),
        }],
        restored_from: None,
    })
    .await
}

/// A person of any role, so that each entry has its own actor.
async fn somebody(role: Role) -> laravel::Result<User> {
    User::factory().role(role).create().await
}

fn counting() -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    db::listen(move |query| sink.lock().unwrap().push(query.sql.clone()));

    seen
}

fn drain(seen: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    std::mem::take(&mut *seen.lock().unwrap())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_activity_page_runs_the_same_queries_for_one_entry_and_for_six(app: Application) -> laravel::Result<()> {
    let manager = somebody(Role::Manager).await?;
    let seen = counting();
    let tours = [
        Tour::factory().create().await?,
        Tour::factory().create().await?,
        Tour::factory().create().await?,
    ];
    entry(&manager, "tours", tours[0].id).await?;

    app.get("/admin/activity").acting_as(&manager).await.assert_ok();
    drain(&seen);
    app.get("/admin/activity").acting_as(&manager).await.assert_ok();
    let one = drain(&seen);

    // Five more by other people: of other tours, of one that is deleted, and of one that is gone.
    let deleted = Tour::factory().deleted().create().await?;
    entry(&somebody(Role::Staff).await?, "tours", tours[1].id).await?;
    entry(&somebody(Role::SuperAdmin).await?, "tours", tours[2].id).await?;
    entry(&somebody(Role::Customer).await?, "tours", tours[0].id).await?;
    entry(&manager, "tours", deleted.id).await?;
    entry(&manager, "tours", 999_999).await?;
    drain(&seen);
    let page = app.get("/admin/activity").acting_as(&manager).await;
    page.assert_ok();
    let six = drain(&seen);

    assert_eq!(ActivityEntry::query().count().await?, 6);
    assert_eq!(six.len(), one.len(), "one entry: {one:#?}\n\nsix entries: {six:#?}");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_records_history_runs_the_same_queries_for_one_entry_and_for_six(app: Application) -> laravel::Result<()> {
    let manager = somebody(Role::Manager).await?;
    let tour = Tour::factory().create().await?;
    let seen = counting();
    let url = format!("/admin/tours/{}", tour.id);
    entry(&manager, "tours", tour.id).await?;

    let history = |count: usize| {
        let (app, manager, url) = (app.clone(), manager.clone(), url.clone());
        async move {
            let response = app.get(&url).acting_as(&manager).await;
            let page = response.assert_inertia();
            page.reload_only(&["activity"]).await.has_count("activity.data", count);
        }
    };

    history(1).await;
    drain(&seen);
    history(1).await;
    let one = drain(&seen);

    for _ in 0..5 {
        entry(&somebody(Role::Staff).await?, "tours", tour.id).await?;
    }
    drain(&seen);
    history(6).await;
    let six = drain(&seen);

    assert_eq!(six.len(), one.len(), "one entry: {one:#?}\n\nsix entries: {six:#?}");

    Ok(())
}
