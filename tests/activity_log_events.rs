//! What the log holds of each screen: deleting and restoring a record, with the person and the values before and after.

use app::admin::actions::{Approve, ApproveSelected, Unapprove};
use app::admin::booking_actions::RestoreBooking;
use app::admin::pages::{SettingsPage, SiteSettings};
use app::admin::resources::{
    BookingResource, FeedbackResource, FlightResource, PackageResource, TourResource, UserResource,
};
use app::models::{ActivityEntry, Booking, Feedback, Flight, Package, PackagePrice, Role, Setting, Tour, User};
use halogen::action::{DeleteAction, RestoreAction};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;
use serde_json::json;

async fn entries_of(resource: &str, key: u64) -> laravel::Result<Vec<Value>> {
    let all = ActivityEntry::query().order_by(ActivityEntry::created_at).get().await?;

    Ok(all
        .iter()
        .map(|entry| serde_json::to_value(entry).expect("an entry is JSON"))
        .filter(|entry| entry["resource"] == resource && entry["record_key"].as_str() == Some(key.to_string().as_str()))
        .collect())
}

/// A record that went to the trash and came back: the delete holds the values it had, the restore is an entry of its
/// own, and both are by the same person.
async fn assert_deleted_then_restored(resource: &str, key: u64, restore: &str, by: &User) -> laravel::Result<()> {
    let entries = entries_of(resource, key).await?;
    for entry in &entries {
        assert_eq!(entry["user_id"], by.id, "{resource}: {entry:#?}");
    }
    let event = |name: &str| entries.iter().find(|entry| entry["event"] == name);
    let deleted = event("deleted").unwrap_or_else(|| panic!("{resource} has no deleted entry: {entries:#?}"));
    assert!(
        deleted["changes"].as_array().is_some_and(|changes| !changes.is_empty()),
        "{resource}: {deleted:#?}"
    );
    assert!(
        event(restore).is_some(),
        "{resource} has no {restore} entry: {entries:#?}"
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn deleting_and_restoring_a_tour_is_logged(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let tour = Tour::factory().create().await?;
    let panel = app.halogen();

    panel
        .call_action::<TourResource, DeleteAction>(tour.id, ())
        .acting_as(&manager)
        .await
        .assert_redirect();
    panel
        .call_action::<TourResource, RestoreAction>(tour.id, ())
        .acting_as(&manager)
        .await
        .assert_redirect();

    assert_deleted_then_restored("tours", tour.id, "restore", &manager).await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn deleting_and_restoring_a_package_is_logged(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let package = Package::factory().create().await?;
    let panel = app.halogen();

    panel
        .call_action::<PackageResource, DeleteAction>(package.id, ())
        .acting_as(&manager)
        .await
        .assert_redirect();
    panel
        .call_action::<PackageResource, RestoreAction>(package.id, ())
        .acting_as(&manager)
        .await
        .assert_redirect();

    assert_deleted_then_restored("packages", package.id, "restore", &manager).await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn deleting_and_restoring_a_flight_is_logged(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let flight = Flight::factory().create().await?;
    let panel = app.halogen();

    panel
        .call_action::<FlightResource, DeleteAction>(flight.id, ())
        .acting_as(&manager)
        .await
        .assert_redirect();
    panel
        .call_action::<FlightResource, RestoreAction>(flight.id, ())
        .acting_as(&manager)
        .await
        .assert_redirect();

    assert_deleted_then_restored("flights", flight.id, "restore", &manager).await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn deleting_and_restoring_a_booking_is_logged(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let booking = Booking::factory().create().await?;
    let panel = app.halogen();

    panel
        .call_action::<BookingResource, DeleteAction>(booking.id, ())
        .acting_as(&manager)
        .await
        .assert_redirect();
    panel
        .call_action::<BookingResource, RestoreBooking>(booking.id, ())
        .acting_as(&manager)
        .await
        .assert_redirect();

    assert_deleted_then_restored("bookings", booking.id, "restore-booking", &manager).await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn deleting_and_restoring_feedback_is_logged(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let feedback = Feedback::factory().create().await?;
    let panel = app.halogen();

    panel
        .call_action::<FeedbackResource, DeleteAction>(feedback.id, ())
        .acting_as(&manager)
        .await
        .assert_redirect();
    panel
        .call_action::<FeedbackResource, RestoreAction>(feedback.id, ())
        .acting_as(&manager)
        .await
        .assert_redirect();

    assert_deleted_then_restored("feedback", feedback.id, "restore", &manager).await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn deleting_and_restoring_a_user_is_logged(app: Application) -> laravel::Result<()> {
    let admin = User::factory().role(Role::SuperAdmin).create().await?;
    let user = User::factory().role(Role::Staff).create().await?;
    let panel = app.halogen();

    panel
        .call_action::<UserResource, DeleteAction>(user.id, ())
        .acting_as(&admin)
        .await
        .assert_redirect();
    panel
        .call_action::<UserResource, RestoreAction>(user.id, ())
        .acting_as(&admin)
        .await
        .assert_redirect();

    assert_deleted_then_restored("users", user.id, "restore", &admin).await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn approving_feedback_is_logged_with_the_value_before_and_after(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let feedback = Feedback::factory().create().await?;
    let panel = app.halogen();

    panel
        .call_action::<FeedbackResource, Approve>(feedback.id, ())
        .acting_as(&manager)
        .await
        .assert_redirect();
    panel
        .call_action::<FeedbackResource, Unapprove>(feedback.id, ())
        .acting_as(&manager)
        .await
        .assert_redirect();

    let entries = entries_of("feedback", feedback.id).await?;
    let listed = |event: &str| -> Option<(Value, Value)> {
        let entry = entries.iter().find(|entry| entry["event"] == event)?;
        assert_eq!(entry["user_id"], manager.id, "{event}");
        let change = entry["changes"]
            .as_array()?
            .iter()
            .find(|change| change["field"] == "is_listed")?;

        Some((change["old"].clone(), change["new"].clone()))
    };
    assert_eq!(listed("approve"), Some((false.into(), true.into())), "{entries:#?}");
    assert_eq!(listed("unapprove"), Some((true.into(), false.into())), "{entries:#?}");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn approving_several_entries_logs_each_with_its_value_before_and_after(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let first = Feedback::factory().create().await?;
    let second = Feedback::factory().create().await?;

    app.halogen()
        .call_bulk_action::<FeedbackResource, ApproveSelected>([first.id, second.id], ())
        .acting_as(&manager)
        .await;

    for feedback in [first, second] {
        let entries = entries_of("feedback", feedback.id).await?;
        assert_eq!(entries.len(), 1, "{entries:#?}");
        assert_eq!(entries[0]["user_id"], manager.id);
        let change = entries[0]["changes"][0].clone();
        assert_eq!(
            (change["field"].clone(), change["old"].clone(), change["new"].clone()),
            ("is_listed".into(), false.into(), true.into()),
            "{entries:#?}"
        );
    }

    Ok(())
}

/// The fields of an entry by name, as `(old, new)`.
fn field(entry: &Value, name: &str) -> Option<(Value, Value)> {
    let change = entry["changes"]
        .as_array()?
        .iter()
        .find(|change| change["field"] == name)?;

    Some((change["old"].clone(), change["new"].clone()))
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn creating_a_user_is_logged_with_the_person_and_the_new_values(app: Application) -> laravel::Result<()> {
    let admin = User::factory().role(Role::SuperAdmin).create().await?;

    app.halogen()
        .store_raw::<UserResource>(
            json!({"name": "Mei", "email": "mei@example.com", "role": "staff", "password": "a-long-password-77"}),
        )
        .acting_as(&admin)
        .await
        .assert_redirect();

    let mei = User::query()
        .filter(User::email.eq("mei@example.com"))
        .first()
        .await?
        .expect("Mei");
    let entries = entries_of("users", mei.id).await?;
    assert_eq!(entries.len(), 1, "{entries:#?}");
    assert_eq!(entries[0]["event"], "created");
    assert_eq!(entries[0]["user_id"], admin.id);
    assert_eq!(field(&entries[0], "name"), Some((Value::Null, "Mei".into())));
    assert_eq!(field(&entries[0], "role"), Some((Value::Null, "staff".into())));

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn making_a_booking_is_logged_under_the_person_who_made_it(app: Application) -> laravel::Result<()> {
    let staff = User::factory().role(Role::Staff).create().await?;
    let package = Package::factory().create().await?;
    let price = create!(PackagePrice::factory() { package: &package, price_sen: 100_000, seats: 5 }).await?;

    app.halogen()
        .store_raw::<BookingResource>(json!({
            "package_id": package.id,
            "contact_name": "Lim Wei Jie",
            "contact_phone": "+60 12-555 0101",
            "guests": [{"name": "Lim Wei Jie", "package_price_id": price.id}],
        }))
        .acting_as(&staff)
        .await
        .assert_redirect_contains("/admin/bookings/");

    let booking = Booking::query().first().await?.expect("the booking");
    let entries = entries_of("bookings", booking.id).await?;
    assert_eq!(entries.len(), 1, "{entries:#?}");
    assert_eq!(entries[0]["event"], "created");
    assert_eq!(entries[0]["user_id"], staff.id);
    assert_eq!(
        field(&entries[0], "contact_name"),
        Some((Value::Null, "Lim Wei Jie".into()))
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn saving_the_site_settings_is_logged_with_each_value_before_and_after(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    create!(Setting::factory() { company_phone: "+60 1 111 1111" }).await?;
    let form = FormData::<SiteSettings>::new()
        .set(SiteSettings::site_name, "Smart TT")
        .set(SiteSettings::company_phone, "+60 12 345 6789")
        .set(SiteSettings::company_email, "hello@example.com")
        .set(SiteSettings::default_language, "en")
        .set(SiteSettings::tour_categories, vec!["Asia".to_string()])
        .set(SiteSettings::default_tour_days, 3)
        .set(SiteSettings::default_tour_nights, 2)
        .set(SiteSettings::default_tour_active, true);

    app.halogen()
        .submit::<SettingsPage>(form)
        .acting_as(&manager)
        .await
        .assert_redirect();

    let entries: Vec<Value> = ActivityEntry::query()
        .get()
        .await?
        .iter()
        .map(|entry| serde_json::to_value(entry).expect("an entry is JSON"))
        .filter(|entry| entry["event"] == "page_saved")
        .collect();
    assert_eq!(entries.len(), 1, "{entries:#?}");
    assert_eq!(entries[0]["user_id"], manager.id);
    assert_eq!(
        field(&entries[0], "company_phone"),
        Some(("+60 1 111 1111".into(), "+60 12 345 6789".into()))
    );

    Ok(())
}
