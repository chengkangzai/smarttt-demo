//! What the demo forbids is refused on the server, for a request that skips the page as much as for a click:
//! every route that takes a file or changes a user, a profile, a password or the company's details.

use app::admin::pages::{Profile, ProfilePage, SettingsPage, SiteSettings};
use app::admin::resources::{FeedbackResource, TourResource, UserResource};
use app::models::{Feedback, Role, Setting, Tour, User};
use halogen::action::{DeleteAction, DeleteBulkAction, RestoreAction, RestoreBulkAction};
use halogen::testing::prelude::*;
use laravel::db::Json;
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::json;

/// The demo with its sample content, and a super admin, who may do all the panel allows.
async fn demo(app: &Application) -> laravel::Result<User> {
    demo_with_disk(app).await.map(|(admin, _)| admin)
}

async fn demo_with_disk(app: &Application) -> laravel::Result<(User, storage::FakeDisk)> {
    let public = storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();

    // The demo's own super admin has no password, and `acting_as` needs only the user.
    let admin = User::query()
        .filter(User::role.eq(Role::SuperAdmin))
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("no super admin"))?;

    Ok((admin, public))
}

fn photo() -> Attachment {
    Attachment::fake_image("photo.png", 64, 64)
}

fn pdf() -> Attachment {
    Attachment::from_data(b"%PDF-1.4\n".to_vec(), "itinerary.pdf")
}

async fn assert_no_upload_was_kept() {
    let local = storage::disk("local").unwrap();
    let kept: Vec<String> = laravel::stream::TryStreamExt::try_collect(local.all_files(""))
        .await
        .unwrap();
    assert!(kept.is_empty(), "{kept:?}");
}

// Files

#[laravel::test(app = app::testing::with_demo_mode)]
async fn no_file_is_taken_by_any_upload_route(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let admin = demo(&app).await?;
    let panel = app.halogen();

    panel
        .upload::<TourResource>(Tour::thumbnail_path, photo())
        .acting_as(&admin)
        .await
        .assert_forbidden();
    panel
        .upload::<TourResource>(Tour::itinerary_path, pdf())
        .acting_as(&admin)
        .await
        .assert_forbidden();
    panel
        .edit_upload::<TourResource>(1, Tour::thumbnail_path, photo())
        .acting_as(&admin)
        .await
        .assert_forbidden();
    panel
        .upload::<FeedbackResource>(Feedback::images, photo())
        .acting_as(&admin)
        .await
        .assert_forbidden();
    app.post("/admin/uploads")
        .attach("file", photo())
        .acting_as(&admin)
        .await
        .assert_forbidden();
    // A CSV import takes a file too.
    app.post("/admin/tours/imports")
        .attach("file", Attachment::from_data(b"name\nx\n".to_vec(), "tours.csv"))
        .acting_as(&admin)
        .await
        .assert_forbidden();

    assert_no_upload_was_kept().await;

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_new_tour_gets_a_sample_photo_and_pdf_whatever_the_request_names(app: Application) -> laravel::Result<()> {
    let (admin, public) = demo_with_disk(&app).await?;
    let form = || {
        FormData::new()
            .set(Tour::name, "Langkawi Break")
            .set(Tour::slug, "langkawi-break")
            .set(Tour::tour_code, "LGK_01")
            .set(Tour::category, "Southeast Asia")
            .set(Tour::days, 4)
            .set(Tour::nights, 3)
            .set(Tour::is_active, true)
            .set(Tour::countries, Json(vec!["Malaysia".to_string()]))
    };

    app.halogen()
        .store::<TourResource>(form())
        .acting_as(&admin)
        .await
        .assert_redirect_contains("/edit");
    app.halogen()
        .store::<TourResource>(
            form()
                .set(Tour::slug, "langkawi-break-2")
                .set(Tour::thumbnail_path, Some("tours/thumbnails/forged.jpg".to_string()))
                .set(Tour::itinerary_path, Some("tours/itineraries/forged.pdf".to_string())),
        )
        .acting_as(&admin)
        .await
        .assert_redirect_contains("/edit");

    for slug in ["langkawi-break", "langkawi-break-2"] {
        let tour = Tour::query().filter(Tour::slug.eq(slug)).first().await?.unwrap();
        let (thumbnail, itinerary) = (tour.thumbnail_path.unwrap(), tour.itinerary_path.unwrap());
        assert!(thumbnail.starts_with("photos/"), "{thumbnail}");
        assert!(itinerary.starts_with("itineraries/"), "{itinerary}");
        public.assert_exists(&thumbnail).await;
        public.assert_exists(&itinerary).await;
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn editing_a_tour_cannot_change_its_files(app: Application) -> laravel::Result<()> {
    let admin = demo(&app).await?;
    let before = Tour::find_or_fail(1).await?;

    app.halogen()
        .update::<TourResource>(
            1,
            FormData::new()
                .set(Tour::name, "Renamed")
                .set(Tour::slug, before.slug.clone())
                .set(Tour::tour_code, before.tour_code.clone())
                .set(Tour::category, before.category.clone())
                .set(Tour::days, before.days)
                .set(Tour::nights, before.nights)
                .set(Tour::is_active, true)
                .set(Tour::countries, before.countries.clone())
                .set(Tour::thumbnail_path, Some("tours/thumbnails/forged.jpg".to_string()))
                .set(Tour::itinerary_path, Some("tours/itineraries/forged.pdf".to_string())),
        )
        .acting_as(&admin)
        .await
        .assert_redirect();

    let after = Tour::find_or_fail(1).await?;
    assert_eq!(after.name, "Renamed");
    assert_eq!(after.thumbnail_path, before.thumbnail_path);
    assert_eq!(after.itinerary_path, before.itinerary_path);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn feedback_an_admin_adds_has_no_images(app: Application) -> laravel::Result<()> {
    let admin = demo(&app).await?;

    app.halogen()
        .store_raw::<FeedbackResource>(json!({
            "content": "Added in the panel",
            "images": ["feedback/forged.jpg"],
        }))
        .acting_as(&admin)
        .await
        .assert_redirect_contains("/feedback/");

    let entry = Feedback::query()
        .filter(Feedback::content.eq("Added in the panel"))
        .first()
        .await?
        .unwrap();
    assert!(entry.images.0.is_empty());

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_public_feedback_form_refuses_images(app: Application) -> laravel::Result<()> {
    let public = storage::fake("public")?;
    demo(&app).await?;
    let entries = Feedback::query().count().await?;

    app.post("/feedback")
        .header("accept", "application/json")
        .attach("images[]", photo())
        .form([("content", "With a picture")])
        .await
        .assert_status(422);

    assert_eq!(Feedback::query().count().await?, entries);
    assert!(
        laravel::stream::TryStreamExt::try_collect::<Vec<String>>(public.all_files("feedback"))
            .await?
            .is_empty()
    );

    app.post("/feedback")
        .form([("content", "Words only")])
        .await
        .assert_redirect();
    assert_eq!(Feedback::query().count().await?, entries + 1);

    Ok(())
}

// Users, profiles and passwords

#[laravel::test(app = app::testing::with_demo_mode)]
async fn users_are_listed_and_viewed_but_never_changed(app: Application) -> laravel::Result<()> {
    let admin = demo(&app).await?;
    let panel = app.halogen();
    let other = User::query().filter(User::role.eq(Role::Staff)).first().await?.unwrap();
    let snapshot = async || {
        User::query()
            .order_by(User::id)
            .get()
            .await
            .map(|users| serde_json::to_value(users).unwrap())
    };
    let before = snapshot().await?;

    panel.index::<UserResource>().acting_as(&admin).await.assert_ok();
    panel.show::<UserResource>(other.id).acting_as(&admin).await.assert_ok();

    panel
        .store_raw::<UserResource>(json!({
            "name": "New", "email": "new@example.com", "role": "staff", "password": "a-long-password",
        }))
        .acting_as(&admin)
        .await
        .assert_forbidden();
    panel
        .update_raw::<UserResource>(other.id, json!({"name": "Renamed", "role": "manager"}))
        .acting_as(&admin)
        .await
        .assert_forbidden();
    panel
        .call_action::<UserResource, DeleteAction>(other.id, ())
        .acting_as(&admin)
        .await
        .assert_forbidden();
    panel
        .call_action::<UserResource, RestoreAction>(other.id, ())
        .acting_as(&admin)
        .await
        .assert_forbidden();
    panel
        .call_bulk_action::<UserResource, DeleteBulkAction>([other.id], ())
        .acting_as(&admin)
        .await
        .assert_forbidden();
    panel
        .call_bulk_action::<UserResource, RestoreBulkAction>([other.id], ())
        .acting_as(&admin)
        .await
        .assert_forbidden();

    assert_eq!(snapshot().await?, before);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn nobody_changes_their_name_or_password(app: Application) -> laravel::Result<()> {
    let admin = demo(&app).await?;

    app.halogen()
        .submit::<ProfilePage>(FormData::new().set(Profile::name, "A New Name"))
        .acting_as(&admin)
        .await
        .assert_forbidden();
    app.put("/admin/password")
        .json(json!({
            "current_password": "x", "password": "a-new-long-password", "password_confirmation": "a-new-long-password",
        }))
        .acting_as(&admin)
        .await
        .assert_forbidden();

    let saved = User::find_or_fail(admin.id).await?;
    assert_eq!(saved.name, admin.name);
    assert_eq!(saved.password.as_str(), admin.password.as_str());

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn there_is_no_password_reset(app: Application) -> laravel::Result<()> {
    let admin = demo(&app).await?;
    let mail = laravel::mail::fake();

    app.get("/admin/forgot-password").await.assert_not_found();
    app.post("/admin/forgot-password")
        .json(json!({ "email": admin.email }))
        .await
        .assert_not_found();
    app.get("/admin/reset-password/some-token").await.assert_not_found();
    app.post("/admin/reset-password")
        .json(json!({
            "email": admin.email, "token": "some-token", "password": "a-new-long-password",
            "password_confirmation": "a-new-long-password",
        }))
        .await
        .assert_not_found();

    mail.assert_nothing_sent();
    assert_eq!(
        User::find_or_fail(admin.id).await?.password.as_str(),
        admin.password.as_str()
    );

    Ok(())
}

// The company's details

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_name_contact_details_and_social_links_stay_as_they_are(app: Application) -> laravel::Result<()> {
    let admin = demo(&app).await?;
    let before = Setting::current().await?;
    let settings = |site_name: &str, phone: &str, link: &str, days: u32| {
        FormData::new()
            .set(SiteSettings::site_name, site_name.to_string())
            .set(SiteSettings::company_phone, phone.to_string())
            .set(SiteSettings::company_email, before.company_email.clone())
            .set(SiteSettings::company_address, before.company_address.clone())
            .set(SiteSettings::default_language, "en".to_string())
            .set(SiteSettings::multi_language_enable, true)
            .set(SiteSettings::facebook_enable, true)
            .set(SiteSettings::facebook_link, Some(link.to_string()))
            .set(SiteSettings::instagram_enable, true)
            .set(SiteSettings::instagram_link, Some(before.instagram_link.clone()))
            .set(SiteSettings::whatsapp_enable, true)
            .set(SiteSettings::whatsapp_link, Some(before.whatsapp_link.clone()))
            .set(SiteSettings::twitter_enable, true)
            .set(SiteSettings::twitter_link, Some(before.twitter_link.clone()))
            .set(SiteSettings::tour_categories, before.tour_categories.0.clone())
            .set(SiteSettings::default_tour_days, days)
            .set(SiteSettings::default_tour_nights, 2u32)
            .set(SiteSettings::default_tour_active, true)
            .set(SiteSettings::deposit_per_guest_sen, 20_000)
    };

    for (site_name, phone, link) in [
        ("Hijacked", before.company_phone.as_str(), before.facebook_link.as_str()),
        ("Smart TT", "+1 555 0199", before.facebook_link.as_str()),
        ("Smart TT", before.company_phone.as_str(), "https://example.com/other"),
    ] {
        app.halogen()
            .submit::<SettingsPage>(settings(site_name, phone, link, 3))
            .acting_as(&admin)
            .await
            .assert_unprocessable()
            .assert_invalid(&["site_name"]);
    }
    assert_eq!(
        serde_json::to_value(Setting::current().await?)?,
        serde_json::to_value(&before)?
    );

    // What is not about the company stays editable.
    app.halogen()
        .submit::<SettingsPage>(settings("Smart TT", &before.company_phone, &before.facebook_link, 6))
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert_eq!(Setting::current().await?.default_tour_days, 6);

    Ok(())
}
