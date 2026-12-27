use std::path::Path;

use app::admin::actions::{Approve, ApproveSelected, Unapprove, UnapproveSelected};
use app::admin::resources::FeedbackResource;
use app::models::{Feedback, User};
use halogen::action::{DeleteAction, DeleteBulkAction};
use halogen::testing::prelude::*;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn the_list_shows_the_newest_feedback_first_and_filters_by_approval(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let older = create!(Feedback::factory().approved() { content: "Older and approved" }).await?;
    let newer = create!(Feedback::factory() { content: "Newer and waiting" }).await?;
    let gone = create!(Feedback::factory().deleted() { content: "Deleted" }).await?;

    app.halogen()
        .index::<FeedbackResource>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .assert_can_see_table_records([&older.id, &newer.id])
        .assert_can_not_see_table_records([&gone.id])
        .equals("records.data.0.id", newer.id)
        .equals("records.data.1.id", older.id);

    app.halogen()
        .filter(Feedback::is_listed, true)
        .index::<FeedbackResource>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .assert_can_see_table_records([&older.id])
        .assert_can_not_see_table_records([&newer.id]);
    app.halogen()
        .filter(Feedback::is_listed, false)
        .index::<FeedbackResource>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .assert_can_see_table_records([&newer.id])
        .assert_can_not_see_table_records([&older.id]);
    Ok(())
}

#[laravel::test]
async fn the_view_shows_the_text_and_the_images(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let feedback = create!(Feedback::factory() {
        content: "Wonderful trip",
        images: vec!["feedback/a.jpg".to_string(), "feedback/b.jpg".to_string()],
    })
    .await?;

    let page = app
        .halogen()
        .show::<FeedbackResource>(feedback.id)
        .acting_as(&admin)
        .await
        .assert_halogen();
    let view = page.resource::<FeedbackResource>();
    view.assert_infolist_entry_state(Feedback::content, "Wonderful trip");
    view.assert_infolist_entry_exists(Feedback::images);
    let images = page
        .prop("record.images")
        .and_then(|images| images.as_array())
        .expect("the images");
    let urls: Vec<_> = images.iter().filter_map(|url| url.as_str()).collect();
    assert!(
        urls.len() == 2 && urls[0].ends_with("/feedback/a.jpg") && urls[1].ends_with("/feedback/b.jpg"),
        "{urls:?}"
    );
    Ok(())
}

#[laravel::test]
async fn approving_and_unapproving_change_what_the_site_lists(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let feedback = Feedback::factory().create().await?;
    let panel = app.halogen();
    assert!(Feedback::approved().get().await?.is_empty());

    panel
        .call_action::<FeedbackResource, Approve>(feedback.id, ())
        .acting_as(&admin)
        .await
        .assert_redirect();
    let listed = Feedback::approved().get().await?;
    assert_eq!(listed.iter().map(|row| row.id).collect::<Vec<_>>(), [feedback.id]);

    panel
        .call_action::<FeedbackResource, Unapprove>(feedback.id, ())
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert!(Feedback::approved().get().await?.is_empty());
    Ok(())
}

#[laravel::test]
async fn feedback_text_is_never_edited_and_an_entry_can_be_deleted(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let feedback = create!(Feedback::factory() { content: "Original words" }).await?;
    let panel = app.halogen();

    panel
        .update_raw::<FeedbackResource>(feedback.id, json!({"content": "Changed words"}))
        .acting_as(&admin)
        .await;
    assert_eq!(Feedback::find_or_fail(feedback.id).await?.content, "Original words");

    panel
        .call_action::<FeedbackResource, DeleteAction>(feedback.id, ())
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert!(Feedback::find_or_fail(feedback.id).await?.deleted_at.is_some());
    Ok(())
}

#[laravel::test]
async fn a_non_admin_cannot_open_the_feedback(app: Application) -> laravel::Result<()> {
    let visitor = User::factory().create().await?;

    app.halogen()
        .index::<FeedbackResource>()
        .acting_as(&visitor)
        .await
        .assert_forbidden();
    app.halogen()
        .index::<FeedbackResource>()
        .await
        .assert_redirect_to("/admin/login");
    Ok(())
}

#[laravel::test]
async fn the_sent_column_is_a_short_date_and_time(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    Feedback::factory().create().await?;

    app.halogen()
        .index::<FeedbackResource>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .equals("resource.table.columns.3.format", "dateTime");

    Ok(())
}

const MEGABYTE: usize = 1024 * 1024;

async fn png(size: usize) -> Attachment {
    let image = Attachment::fake_image("photo.png", 64, 64);
    let mut bytes = image.read(Path::new(".")).await.expect("the fake image").to_vec();
    bytes.resize(size.max(bytes.len()), 0);

    Attachment::from_data(bytes, "photo.png")
}

/// Uploads `file` on the create page. The session that holds the upload is the response's.
async fn upload(app: &Application, admin: &User, file: Attachment, session: Option<&TestResponse>) -> TestResponse {
    let request = app
        .halogen()
        .upload::<FeedbackResource>(Feedback::images, file)
        .acting_as(admin);
    match session {
        Some(session) => request.with_cookies_from(session).await,
        None => request.await,
    }
}

#[laravel::test]
async fn an_admin_adds_an_entry_with_images_that_waits_for_approval(app: Application) -> laravel::Result<()> {
    let public = storage::fake("public")?;
    let admin = User::factory().admin().create().await?;
    let first = upload(&app, &admin, png(2048).await, None).await;
    let second = upload(
        &app,
        &admin,
        Attachment::from_data(b"GIF89a".to_vec(), "wave.gif"),
        Some(&first),
    )
    .await;
    let tokens = [first.assert_upload_token(), second.assert_upload_token()];

    app.halogen()
        .store_raw::<FeedbackResource>(json!({
            "name": "Ana Lee",
            "content": "Added by the office",
            "images": tokens,
            "is_listed": true,
        }))
        .acting_as(&admin)
        .with_cookies_from(&first)
        .await
        .assert_redirect();

    let entry = Feedback::query().first().await?.expect("the entry");
    assert_eq!(entry.name.as_deref(), Some("Ana Lee"));
    assert_eq!(entry.content, "Added by the office");
    assert!(!entry.is_listed, "an entry an admin adds waits for approval");
    assert_eq!(entry.images.0.len(), 2);
    for path in &entry.images.0 {
        assert!(path.starts_with("feedback/"), "{path}");
        public.assert_exists(path).await;
    }
    app.get("/").await.assert_dont_see("Added by the office");

    app.halogen()
        .store_raw::<FeedbackResource>(json!({"content": "No name, no images"}))
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert_eq!(Feedback::query().count().await?, 2);
    let bare = Feedback::find_or_fail(entry.id + 1).await?;
    assert!(bare.name.is_none() && bare.images.0.is_empty() && !bare.is_listed);
    Ok(())
}

#[laravel::test]
async fn an_entry_needs_content_and_takes_at_most_five_real_images_of_five_megabytes(
    app: Application,
) -> laravel::Result<()> {
    storage::fake("public")?;
    let admin = User::factory().admin().create().await?;
    let panel = app.halogen();

    for (input, field) in [
        (json!({"content": ""}), "content"),
        (json!({"content": "x".repeat(5001)}), "content"),
        (json!({"content": "Fine", "name": "x".repeat(256)}), "name"),
    ] {
        panel
            .store_raw::<FeedbackResource>(input)
            .acting_as(&admin)
            .await
            .assert_unprocessable()
            .assert_invalid(&[field]);
    }
    assert_eq!(Feedback::query().count().await?, 0);

    let first = upload(&app, &admin, png(2048).await, None).await;
    let mut tokens = vec![first.assert_upload_token()];
    for number in 2..=6 {
        let more = upload(&app, &admin, png(2048 + number).await, Some(&first)).await;
        tokens.push(more.assert_upload_token());
    }
    panel
        .store_raw::<FeedbackResource>(json!({"content": "Six images", "images": tokens}))
        .acting_as(&admin)
        .with_cookies_from(&first)
        .await
        .assert_unprocessable()
        .assert_invalid(&["images"]);
    tokens.pop();
    panel
        .store_raw::<FeedbackResource>(json!({"content": "Five images", "images": tokens}))
        .acting_as(&admin)
        .with_cookies_from(&first)
        .await
        .assert_redirect();

    let text = Attachment::from_data(b"just some words".to_vec(), "notes.txt");
    let renamed_pdf = Attachment::from_data(b"%PDF-1.4\n".to_vec(), "photo.png");
    for file in [text, renamed_pdf, png(5 * MEGABYTE + 1024).await] {
        upload(&app, &admin, file, None).await.assert_upload_invalid();
    }
    Ok(())
}

#[laravel::test]
async fn approving_several_entries_at_once_puts_them_on_the_home_page(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let waiting = create!(Feedback::factory() { content: "Waiting entry one" }).await?;
    let other = create!(Feedback::factory() { content: "Waiting entry two" }).await?;
    let listed = create!(Feedback::factory().approved() { content: "Already listed" }).await?;
    let untouched = create!(Feedback::factory() { content: "Left alone" }).await?;
    let panel = app.halogen();

    panel
        .call_bulk_action::<FeedbackResource, ApproveSelected>([waiting.id, other.id, listed.id], ())
        .acting_as(&admin)
        .await
        .assert_redirect();
    app.get("/")
        .await
        .assert_see("Waiting entry one")
        .assert_see("Waiting entry two")
        .assert_see("Already listed")
        .assert_dont_see("Left alone");

    panel
        .call_bulk_action::<FeedbackResource, UnapproveSelected>([waiting.id, listed.id], ())
        .acting_as(&admin)
        .await
        .assert_redirect();
    app.get("/")
        .await
        .assert_see("Waiting entry two")
        .assert_dont_see("Waiting entry one")
        .assert_dont_see("Already listed");

    panel
        .call_bulk_action::<FeedbackResource, DeleteBulkAction>([other.id, untouched.id], ())
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert!(Feedback::find_or_fail(other.id).await?.deleted_at.is_some());
    assert!(Feedback::find_or_fail(untouched.id).await?.deleted_at.is_some());
    assert!(Feedback::find_or_fail(waiting.id).await?.deleted_at.is_none());
    app.get("/").await.assert_dont_see("Waiting entry two");
    Ok(())
}

#[laravel::test]
async fn the_view_page_is_titled_with_the_name_and_decides_while_reading(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let named = create!(Feedback::factory() { name: Some("Ana Lee".to_string()), content: "Great trip" }).await?;
    let nameless =
        create!(Feedback::factory() { name: None::<String>, content: "No name given", is_listed: true }).await?;
    let panel = app.halogen();

    // The page has the buttons that apply: a waiting entry can be approved, and an approved one taken off.
    for (entry, title, buttons) in [
        (&named, "Ana Lee", ["approve", "delete"]),
        (&nameless, "Anonymous", ["unapprove", "delete"]),
    ] {
        let page = panel
            .show::<FeedbackResource>(entry.id)
            .acting_as(&admin)
            .await
            .assert_halogen();
        page.equals("record.$title", title);
        let view = page.resource::<FeedbackResource>();
        view.assert_infolist_entry_exists(Feedback::is_listed)
            .assert_infolist_entry_exists(Feedback::created_at);
        let actions = page.page().props["headerActions"].as_array().unwrap().clone();
        let names: Vec<_> = actions.iter().map(|action| action["name"].as_str().unwrap()).collect();
        assert_eq!(names, buttons, "{title}");
    }
    Ok(())
}

#[laravel::test]
async fn a_non_admin_cannot_add_or_bulk_change_feedback(app: Application) -> laravel::Result<()> {
    let visitor = User::factory().create().await?;
    let waiting = create!(Feedback::factory() { content: "Waiting" }).await?;
    let panel = app.halogen();

    panel
        .create::<FeedbackResource>()
        .acting_as(&visitor)
        .await
        .assert_forbidden();
    panel
        .store_raw::<FeedbackResource>(json!({"content": "Sneaked in"}))
        .acting_as(&visitor)
        .await
        .assert_forbidden();
    panel
        .call_bulk_action::<FeedbackResource, ApproveSelected>([waiting.id], ())
        .acting_as(&visitor)
        .await
        .assert_forbidden();
    panel
        .call_bulk_action::<FeedbackResource, DeleteBulkAction>([waiting.id], ())
        .acting_as(&visitor)
        .await
        .assert_forbidden();

    assert_eq!(Feedback::query().count().await?, 1);
    assert!(!Feedback::find_or_fail(waiting.id).await?.is_listed);
    assert!(Feedback::find_or_fail(waiting.id).await?.deleted_at.is_none());
    Ok(())
}
