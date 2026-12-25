use app::admin::resources::TourResource;
use app::models::{Setting, Tour, User};
use halogen::action::{DeleteAction, RestoreAction};
use halogen::testing::prelude::*;
use laravel::db::Json;
use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const CATEGORIES: [&str; 3] = ["Asia", "Southeast Asia", "Local"];

fn names(categories: &[&str]) -> Json<Vec<String>> {
    Json(categories.iter().map(|name| name.to_string()).collect())
}

/// The settings row the tour form reads its categories and defaults from.
async fn settings() -> laravel::Result<Setting> {
    create!(Setting::factory() { tour_categories: names(&CATEGORIES) }).await
}

/// A photo and an itinerary waiting on the create page, and the response whose session holds them.
struct Uploads {
    photo: String,
    itinerary: String,
    session: TestResponse,
}

async fn upload_files(app: &Application, admin: &User) -> Uploads {
    storage::fake("public").expect("a fake disk");
    let panel = app.halogen();
    let photo = panel
        .upload::<TourResource>(Tour::thumbnail_path, Attachment::fake_image("photo.png", 64, 64))
        .acting_as(admin)
        .await;
    let itinerary = panel
        .upload::<TourResource>(
            Tour::itinerary_path,
            Attachment::from_data(b"%PDF-1.4\n".to_vec(), "itinerary.pdf"),
        )
        .acting_as(admin)
        .with_cookies_from(&photo)
        .await;

    Uploads {
        photo: photo.assert_upload_token(),
        itinerary: itinerary.assert_upload_token(),
        session: photo,
    }
}

fn penang_form(uploads: &Uploads) -> FormData<Tour> {
    FormData::new()
        .set(Tour::name, "Penang Getaway")
        .set(Tour::slug, "penang-getaway")
        .set(Tour::tour_code, "PNG_02")
        .set(Tour::category, "Southeast Asia")
        .set(Tour::days, 3)
        .set(Tour::nights, 2)
        .set(Tour::is_active, true)
        .set(Tour::countries, Json(vec!["Malaysia".to_string()]))
        .set(Tour::thumbnail_path, Some(uploads.photo.clone()))
        .set(Tour::itinerary_path, Some(uploads.itinerary.clone()))
}

/// The create page's form field called `name`, wherever its tab puts it.
fn field(form: &Value, name: &str) -> Value {
    fn find(value: &Value, name: &str) -> Option<Value> {
        match value {
            Value::Object(object) => {
                if object.get("name").and_then(Value::as_str) == Some(name) && object.contains_key("component") {
                    return Some(value.clone());
                }
                object.values().find_map(|child| find(child, name))
            }
            Value::Array(items) => items.iter().find_map(|child| find(child, name)),
            _ => None,
        }
    }

    find(form, name).unwrap_or_else(|| panic!("no `{name}` field in the form"))
}

#[laravel::test]
async fn an_admin_creates_edits_deletes_and_restores_a_tour(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    settings().await?;
    let uploads = upload_files(&app, &admin).await;
    let panel = app.halogen();

    panel
        .store::<TourResource>(penang_form(&uploads))
        .acting_as(&admin)
        .with_cookies_from(&uploads.session)
        .await
        .assert_redirect_contains("/edit");
    let tour = Tour::query()
        .filter(Tour::slug.eq("penang-getaway"))
        .first()
        .await?
        .expect("the tour was created");
    assert_eq!((tour.tour_code.as_str(), tour.days, tour.nights), ("PNG_02", 3, 2));
    assert_eq!(tour.countries.0, ["Malaysia"]);
    assert!(tour.is_active);

    let edit = panel
        .edit::<TourResource>(tour.id)
        .acting_as(&admin)
        .await
        .assert_halogen()
        .resource::<TourResource>();
    panel
        .update::<TourResource>(tour.id, edit.submitted().set(Tour::name, "Penang Island"))
        .acting_as(&admin)
        .await
        .assert_redirect_to(panel.edit_url::<TourResource>(tour.id));
    assert_eq!(Tour::find_or_fail(tour.id).await?.name, "Penang Island");

    panel
        .call_action::<TourResource, DeleteAction>(tour.id, ())
        .acting_as(&admin)
        .await
        .assert_redirect_to(panel.index_url::<TourResource>());
    let deleted = Tour::find_or_fail(tour.id).await?;
    assert!(deleted.deleted_at.is_some(), "the tour stays in the trash");
    assert!(Tour::public().get().await?.is_empty());

    panel
        .call_action::<TourResource, RestoreAction>(tour.id, ())
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert!(Tour::find_or_fail(tour.id).await?.deleted_at.is_none());
    assert_eq!(Tour::public().get().await?.len(), 1);
    Ok(())
}

#[laravel::test]
async fn the_list_shows_the_tour_columns_and_finds_tours_by_search_and_filters(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let penang = create!(Tour::factory() { name: "Penang Island", tour_code: "DEMO_PENANG" }).await?;
    let melaka = create!(Tour::factory() { name: "Melaka Walk", tour_code: "MLK_01" }).await?;
    let resting = create!(Tour::factory().inactive() { name: "Resting Tour" }).await?;
    let gone = create!(Tour::factory().deleted() { name: "Gone Tour" }).await?;

    let page = app
        .halogen()
        .index::<TourResource>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .resource::<TourResource>();
    page.assert_table_column_exists(Tour::thumbnail_path)
        .assert_table_column_exists(Tour::name)
        .assert_table_column_exists(Tour::tour_code)
        .assert_table_column_exists(Tour::category)
        .assert_table_column_exists(Tour::days)
        .assert_table_column_exists(Tour::is_active);
    page.assert_can_see_table_records([&penang.id, &melaka.id, &resting.id])
        .assert_can_not_see_table_records([&gone.id]);

    app.halogen()
        .search("Penang")
        .index::<TourResource>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .assert_can_see_table_records([&penang.id])
        .assert_can_not_see_table_records([&melaka.id]);
    app.halogen()
        .search("MLK_01")
        .index::<TourResource>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .assert_can_see_table_records([&melaka.id])
        .assert_can_not_see_table_records([&penang.id]);

    app.halogen()
        .filter(Tour::is_active, false)
        .index::<TourResource>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .assert_can_see_table_records([&resting.id])
        .assert_can_not_see_table_records([&penang.id, &melaka.id]);

    app.halogen()
        .filter_named("trashed", false)
        .index::<TourResource>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .assert_can_see_table_records([&gone.id])
        .assert_can_not_see_table_records([&penang.id]);
    Ok(())
}

#[laravel::test]
async fn a_non_admin_is_refused_on_the_resource(app: Application) -> laravel::Result<()> {
    let visitor = User::factory().create().await?;
    let unverified_admin = User::factory().admin().unverified().create().await?;

    for user in [&visitor, &unverified_admin] {
        app.halogen()
            .index::<TourResource>()
            .acting_as(user)
            .await
            .assert_forbidden();
    }
    app.halogen()
        .index::<TourResource>()
        .await
        .assert_redirect_to("/admin/login");
    Ok(())
}

#[laravel::test]
async fn a_slug_that_is_taken_or_reserved_or_not_a_url_part_is_refused(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    settings().await?;
    let uploads = upload_files(&app, &admin).await;
    create!(Tour::factory() { slug: "penang-getaway" }).await?;
    let panel = app.halogen();

    for slug in [
        "penang-getaway",
        "search",
        "Penang Getaway",
        "penang/getaway",
        "-penang",
        "penang--getaway",
        "pénang",
    ] {
        panel
            .store::<TourResource>(penang_form(&uploads).set(Tour::slug, slug))
            .acting_as(&admin)
            .with_cookies_from(&uploads.session)
            .await
            .assert_unprocessable()
            .assert_invalid(&["slug"]);
    }
    assert_eq!(Tour::query().count().await?, 1);

    panel
        .store::<TourResource>(penang_form(&uploads).set(Tour::slug, "penang-2"))
        .acting_as(&admin)
        .with_cookies_from(&uploads.session)
        .await
        .assert_redirect_contains("/edit");
    Ok(())
}

#[laravel::test]
async fn names_codes_and_counts_are_checked(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    settings().await?;
    let uploads = upload_files(&app, &admin).await;
    let too_long = "x".repeat(256);
    let panel = app.halogen();
    let valid = json!({
        "name": "Penang Getaway", "slug": "penang-getaway", "tour_code": "PNG_02", "category": "Southeast Asia",
        "days": 3, "nights": 2, "is_active": true, "countries": ["Malaysia"],
        "thumbnail_path": uploads.photo, "itinerary_path": uploads.itinerary,
    });
    let with = |field: &str, value: Value| {
        let mut input = valid.clone();
        input[field] = value;
        input
    };

    for (input, field) in [
        (with("name", json!("")), "name"),
        (with("name", json!(too_long)), "name"),
        (with("tour_code", json!(too_long)), "tour_code"),
        (with("category", json!("")), "category"),
        (with("days", json!(-1)), "days"),
        (with("nights", json!(-1)), "nights"),
    ] {
        panel
            .store_raw::<TourResource>(input)
            .acting_as(&admin)
            .with_cookies_from(&uploads.session)
            .await
            .assert_unprocessable()
            .assert_invalid(&[field]);
    }
    assert_eq!(Tour::query().count().await?, 0);

    panel
        .store_raw::<TourResource>(with("days", json!(0)))
        .acting_as(&admin)
        .with_cookies_from(&uploads.session)
        .await
        .assert_redirect_contains("/edit");
    Ok(())
}

#[laravel::test]
async fn the_category_must_be_one_of_the_settings_and_the_server_checks_it(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    settings().await?;
    let uploads = upload_files(&app, &admin).await;
    let panel = app.halogen();

    for category in ["Atlantis", "3", "asia ", ""] {
        panel
            .store::<TourResource>(penang_form(&uploads).set(Tour::category, category))
            .acting_as(&admin)
            .with_cookies_from(&uploads.session)
            .await
            .assert_unprocessable()
            .assert_invalid(&["category"]);
    }
    assert_eq!(Tour::query().count().await?, 0);

    panel
        .store::<TourResource>(penang_form(&uploads).set(Tour::category, "Local"))
        .acting_as(&admin)
        .with_cookies_from(&uploads.session)
        .await
        .assert_redirect_contains("/edit");

    let tour = Tour::query().first().await?.expect("the tour");
    let edit = panel
        .edit::<TourResource>(tour.id)
        .acting_as(&admin)
        .await
        .assert_halogen()
        .resource::<TourResource>();
    panel
        .update::<TourResource>(tour.id, edit.submitted().set(Tour::category, "Atlantis"))
        .acting_as(&admin)
        .await
        .assert_unprocessable()
        .assert_invalid(&["category"]);
    assert_eq!(Tour::find_or_fail(tour.id).await?.category, "Local");
    Ok(())
}

#[laravel::test]
async fn a_category_added_in_the_settings_is_offered_and_accepted_at_once(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let mut setting = create!(Setting::factory() { tour_categories: names(&["Asia"]) }).await?;
    let uploads = upload_files(&app, &admin).await;
    let panel = app.halogen();

    let offered = |response: TestResponse| response.text().to_string();
    let before = offered(panel.options::<TourResource>(Tour::category).acting_as(&admin).await);
    assert!(before.contains("Asia") && !before.contains("Local"), "{before}");
    panel
        .store::<TourResource>(penang_form(&uploads).set(Tour::category, "Local"))
        .acting_as(&admin)
        .with_cookies_from(&uploads.session)
        .await
        .assert_unprocessable()
        .assert_invalid(&["category"]);

    update!(setting {
        tour_categories: names(&["Asia", "Local"])
    })
    .await?;

    let after = offered(panel.options::<TourResource>(Tour::category).acting_as(&admin).await);
    assert!(after.contains("Local"), "{after}");
    panel
        .store::<TourResource>(penang_form(&uploads).set(Tour::category, "Local"))
        .acting_as(&admin)
        .with_cookies_from(&uploads.session)
        .await
        .assert_redirect_contains("/edit");
    Ok(())
}

#[laravel::test]
async fn a_tour_whose_category_has_left_the_list_still_opens_and_saves(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    settings().await?;
    let tour = create!(Tour::factory() {
        category: "Retired",
        thumbnail_path: "tours/thumbnails/a.jpg".to_string(),
        itinerary_path: "tours/itineraries/a.pdf".to_string(),
    })
    .await?;
    let panel = app.halogen();

    let edit = panel
        .edit::<TourResource>(tour.id)
        .acting_as(&admin)
        .await
        .assert_halogen()
        .equals("optionLabels.category", "Retired")
        .resource::<TourResource>();

    panel
        .update::<TourResource>(tour.id, edit.submitted().set(Tour::name, "Renamed"))
        .acting_as(&admin)
        .await
        .assert_redirect();
    let saved = Tour::find_or_fail(tour.id).await?;
    assert_eq!((saved.name.as_str(), saved.category.as_str()), ("Renamed", "Retired"));

    // A save changes the record, so the next one starts from a fresh copy of the form.
    let edit = panel
        .edit::<TourResource>(tour.id)
        .acting_as(&admin)
        .await
        .assert_halogen()
        .resource::<TourResource>();
    panel
        .update::<TourResource>(tour.id, edit.submitted().set(Tour::category, "Local"))
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert_eq!(Tour::find_or_fail(tour.id).await?.category, "Local");
    Ok(())
}

#[laravel::test]
async fn a_new_tour_starts_with_the_days_nights_and_state_from_the_settings(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let mut setting = create!(Setting::factory() {
        default_tour_days: 7,
        default_tour_nights: 6,
        default_tour_active: false,
    })
    .await?;
    let panel = app.halogen();

    let defaults = |form: &Value| {
        (
            field(form, "days")["default"].clone(),
            field(form, "nights")["default"].clone(),
            field(form, "is_active")["default"].clone(),
        )
    };
    let page = panel.create::<TourResource>().acting_as(&admin).await.assert_halogen();
    assert_eq!(
        defaults(&page.page().props["resource"]["form"]),
        (json!(7), json!(6), json!(false))
    );

    update!(setting {
        default_tour_days: 2,
        default_tour_nights: 1,
        default_tour_active: true
    })
    .await?;

    let page = panel.create::<TourResource>().acting_as(&admin).await.assert_halogen();
    assert_eq!(
        defaults(&page.page().props["resource"]["form"]),
        (json!(2), json!(1), json!(true))
    );
    Ok(())
}

#[laravel::test]
async fn the_form_has_a_tab_for_the_tour_and_a_tab_for_its_highlights(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    let page = app
        .halogen()
        .create::<TourResource>()
        .acting_as(&admin)
        .await
        .assert_halogen();
    let tabs = &page.page().props["resource"]["form"]["components"][0];
    assert_eq!(tabs["component"], "Tabs");
    let labels: Vec<&str> = tabs["children"]
        .as_array()
        .expect("the tabs")
        .iter()
        .filter_map(|tab| tab["label"].as_str())
        .collect();
    assert_eq!(labels, ["Tour details", "Highlights"]);
    assert_eq!(
        field(&page.page().props["resource"]["form"], "live_highlights")["component"],
        "Repeater"
    );
    Ok(())
}

#[laravel::test]
async fn countries_a_photo_and_an_itinerary_are_needed_to_create_a_tour(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    settings().await?;
    let uploads = upload_files(&app, &admin).await;
    let panel = app.halogen();

    for (form, field) in [
        (
            penang_form(&uploads).set(Tour::countries, Json(Vec::<String>::new())),
            "countries",
        ),
        (
            penang_form(&uploads).set(Tour::thumbnail_path, None::<String>),
            "thumbnail_path",
        ),
        (
            penang_form(&uploads).set(Tour::itinerary_path, None::<String>),
            "itinerary_path",
        ),
    ] {
        panel
            .store::<TourResource>(form)
            .acting_as(&admin)
            .with_cookies_from(&uploads.session)
            .await
            .assert_unprocessable()
            .assert_invalid(&[field]);
    }
    assert_eq!(Tour::query().count().await?, 0);

    panel
        .store::<TourResource>(penang_form(&uploads))
        .acting_as(&admin)
        .with_cookies_from(&uploads.session)
        .await
        .assert_redirect_contains("/edit");
    Ok(())
}

#[laravel::test]
async fn an_edit_that_keeps_the_current_files_saves_and_one_that_drops_them_does_not(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    settings().await?;
    let tour = create!(Tour::factory() {
        thumbnail_path: "tours/thumbnails/a.jpg".to_string(),
        itinerary_path: "tours/itineraries/a.pdf".to_string(),
    })
    .await?;
    let panel = app.halogen();

    let edit = panel
        .edit::<TourResource>(tour.id)
        .acting_as(&admin)
        .await
        .assert_halogen()
        .resource::<TourResource>();
    panel
        .update::<TourResource>(tour.id, edit.submitted().set(Tour::name, "Renamed"))
        .acting_as(&admin)
        .await
        .assert_redirect();
    let saved = Tour::find_or_fail(tour.id).await?;
    assert_eq!(saved.name, "Renamed");
    assert_eq!(saved.thumbnail_path.as_deref(), Some("tours/thumbnails/a.jpg"));
    assert_eq!(saved.itinerary_path.as_deref(), Some("tours/itineraries/a.pdf"));

    // A save changes the record, so the next one starts from a fresh copy of the form.
    let edit = panel
        .edit::<TourResource>(tour.id)
        .acting_as(&admin)
        .await
        .assert_halogen()
        .resource::<TourResource>();
    for (form, field) in [
        (
            edit.submitted().set(Tour::thumbnail_path, None::<String>),
            "thumbnail_path",
        ),
        (
            edit.submitted().set(Tour::itinerary_path, None::<String>),
            "itinerary_path",
        ),
        (
            edit.submitted().set(Tour::countries, Json(Vec::<String>::new())),
            "countries",
        ),
    ] {
        panel
            .update::<TourResource>(tour.id, form)
            .acting_as(&admin)
            .await
            .assert_unprocessable()
            .assert_invalid(&[field]);
    }
    Ok(())
}
