use app::admin::actions::{Approve, Unapprove};
use app::admin::resources::FeedbackResource;
use app::models::{Feedback, User};
use halogen::testing::prelude::*;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;

const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49,
    0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xfc, 0xcf, 0xc0, 0x50, 0x0f, 0x00, 0x04, 0x85, 0x01, 0x80, 0x84, 0xa9, 0x8c,
    0x21, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

async fn stored_files() -> laravel::Result<Vec<String>> {
    let files: Vec<String> = storage::disk("public")?.files("feedback").try_collect().await?;
    Ok(files)
}

#[laravel::test]
async fn only_approved_feedback_is_listed(_app: Application) -> laravel::Result<()> {
    let pending = Feedback::factory().create().await?;
    let approved = Feedback::factory().approved().create().await?;
    let deleted = Feedback::factory().approved().deleted().create().await?;

    let ids: Vec<u64> = Feedback::approved()
        .get()
        .await?
        .iter()
        .map(|feedback| feedback.id)
        .collect();

    assert_eq!(ids, vec![approved.id]);
    assert!(!ids.contains(&pending.id));
    assert!(!ids.contains(&deleted.id));

    Ok(())
}

#[laravel::test]
async fn a_submission_is_saved_waiting_for_approval(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;

    app.post("/feedback")
        .form([("name", "Mei Ling"), ("content", "Lovely trip")])
        .attach("images[]", Attachment::from_data(PNG, "holiday.jpg"))
        .await
        .assert_redirect_to("/#feedback")
        .assert_session_has("status", "Your feedback has been submitted.");

    let saved = Feedback::query().get().await?;
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].name.as_deref(), Some("Mei Ling"));
    assert_eq!(saved[0].content, "Lovely trip");
    assert!(!saved[0].is_listed);

    let path = &saved[0].images.0[0];
    assert!(path.starts_with("feedback/"), "{path}");
    assert!(path.ends_with(".png"), "extension comes from the content: {path}");
    assert!(!path.contains("holiday"), "{path}");
    disk.assert_exists(path).await;

    Ok(())
}

#[laravel::test]
async fn the_visitor_sees_the_thank_you_message(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    app.post("/feedback")
        .form([("content", "Lovely trip")])
        .follow_redirects()
        .await
        .assert_ok()
        .assert_see("Thank you!")
        .assert_see("Your feedback has been submitted.")
        .assert_see("id=\"feedback\"");

    let saved = Feedback::query().get().await?;
    assert_eq!(saved[0].name, None);

    Ok(())
}

#[laravel::test]
async fn the_visitor_cannot_approve_their_own_feedback(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    app.post("/feedback")
        .form([("content", "Lovely trip"), ("is_listed", "1")])
        .await
        .assert_redirect_to("/#feedback");

    let saved = Feedback::query().get().await?;
    assert_eq!(saved.len(), 1);
    assert!(!saved[0].is_listed);
    assert!(Feedback::approved().get().await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn every_image_gets_its_own_random_name(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    app.post("/feedback")
        .form([("content", "Two photos")])
        .attach("images[]", Attachment::fake_image("same.png", 8, 8))
        .attach("images[]", Attachment::fake_image("same.png", 8, 8))
        .await
        .assert_redirect_to("/#feedback");

    let saved = Feedback::query().get().await?;
    let paths = &saved[0].images.0;
    assert_eq!(paths.len(), 2);
    assert_ne!(paths[0], paths[1]);
    assert_eq!(stored_files().await?.len(), 2);

    Ok(())
}

fn image_of(size: usize) -> Vec<u8> {
    let mut bytes = PNG.to_vec();
    bytes.resize(size, 0);
    bytes
}

async fn assert_nothing_kept() -> laravel::Result<()> {
    assert!(Feedback::query().get().await?.is_empty());
    assert!(stored_files().await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn content_is_required(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    app.post("/feedback")
        .from("/")
        .form([("name", "Mei Ling"), ("content", "")])
        .await
        .assert_redirect_back_with_errors(&["content"])
        .assert_session_has_input("name", "Mei Ling");

    assert_nothing_kept().await
}

#[laravel::test]
async fn a_long_name_or_text_is_refused(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    app.post("/feedback")
        .from("/")
        .form([("name", "n".repeat(256)), ("content", "ok".to_string())])
        .await
        .assert_invalid(&["name"]);
    app.post("/feedback")
        .from("/")
        .form([("content", "c".repeat(5001))])
        .await
        .assert_invalid(&["content"]);
    app.post("/feedback")
        .form([("name", "n".repeat(255)), ("content", "c".repeat(5000))])
        .await
        .assert_redirect_to("/#feedback");

    Ok(())
}

#[laravel::test]
async fn a_text_file_named_png_is_refused(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    app.post("/feedback")
        .from("/")
        .form([("content", "Look at this")])
        .attach(
            "images[]",
            Attachment::from_data(b"just some words".to_vec(), "fake.png"),
        )
        .await
        .assert_invalid(&["images"]);

    assert_nothing_kept().await
}

#[laravel::test]
async fn an_svg_is_refused(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;

    app.post("/feedback")
        .from("/")
        .form([("content", "Look at this")])
        .attach("images[]", Attachment::from_data(svg.to_vec(), "logo.svg"))
        .await
        .assert_invalid(&["images"]);

    assert_nothing_kept().await
}

#[laravel::test]
async fn jpeg_webp_and_gif_images_are_accepted(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    let jpeg = [
        0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0, 0xFF, 0xD9,
    ];
    let gif = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
    let webp = b"RIFF\x1a\x00\x00\x00WEBPVP8L\x0d\x00\x00\x00\x2f\x00\x00\x00\x10\x07\x10\x11\x11\x88\x88\xfe\x07\x00";

    app.post("/feedback")
        .form([("content", "Three formats")])
        .attach("images[]", Attachment::from_data(jpeg.to_vec(), "a.jpg"))
        .attach("images[]", Attachment::from_data(gif.to_vec(), "b.gif"))
        .attach("images[]", Attachment::from_data(webp.to_vec(), "c.webp"))
        .await
        .assert_redirect_to("/#feedback");

    let saved = Feedback::query().get().await?;
    let extensions: Vec<&str> = saved[0]
        .images
        .0
        .iter()
        .map(|path| path.rsplit('.').next().unwrap())
        .collect();
    assert_eq!(extensions, ["jpg", "gif", "webp"]);

    Ok(())
}

#[laravel::test]
async fn a_sixth_image_is_refused(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    let mut request = app.post("/feedback").from("/").form([("content", "Too many")]);
    for _ in 0..6 {
        request = request.attach("images[]", Attachment::from_data(PNG, "a.png"));
    }
    request.await.assert_invalid(&["images"]);

    let mut request = app.post("/feedback").form([("content", "Just enough")]);
    for _ in 0..5 {
        request = request.attach("images[]", Attachment::from_data(PNG, "a.png"));
    }
    request.await.assert_redirect_to("/#feedback");

    assert_eq!(stored_files().await?.len(), 5);

    Ok(())
}

#[laravel::test]
async fn an_image_over_five_megabytes_is_refused(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    app.post("/feedback")
        .from("/")
        .form([("content", "Huge")])
        .attach(
            "images[]",
            Attachment::from_data(image_of(5 * 1024 * 1024 + 1), "big.png"),
        )
        .await
        .assert_invalid(&["images"]);
    assert_nothing_kept().await?;

    app.post("/feedback")
        .form([("content", "Big but fine")])
        .attach("images[]", Attachment::from_data(image_of(5 * 1024 * 1024), "big.png"))
        .await
        .assert_redirect_to("/#feedback");

    Ok(())
}

#[laravel::test]
async fn five_images_of_the_largest_size_are_accepted(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    let mut request = app.post("/feedback").form([("content", "Five big photos")]);
    for _ in 0..5 {
        request = request.attach("images[]", Attachment::from_data(image_of(5 * 1024 * 1024), "big.png"));
    }
    request.await.assert_redirect_to("/#feedback");

    assert_eq!(stored_files().await?.len(), 5);

    Ok(())
}

#[laravel::test]
async fn one_bad_image_keeps_the_good_ones_out_too(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    app.post("/feedback")
        .from("/")
        .form([("content", "Mixed")])
        .attach("images[]", Attachment::from_data(PNG, "good.png"))
        .attach("images[]", Attachment::from_data(b"nope".to_vec(), "bad.png"))
        .await
        .assert_invalid(&["images"]);

    assert_nothing_kept().await
}

#[laravel::test]
async fn files_are_removed_when_the_row_cannot_be_saved(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    laravel::db::query!("ALTER TABLE feedback DROP COLUMN images")
        .statement()
        .await?;

    app.post("/feedback")
        .form([("content", "Will not save")])
        .attach("images[]", Attachment::from_data(PNG, "a.png"))
        .attach("images[]", Attachment::from_data(PNG, "b.png"))
        .await
        .assert_status(500);

    assert!(stored_files().await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn errors_show_beside_the_field_and_the_typed_text_stays(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    app.post("/feedback")
        .from("/")
        .form([("name", "Mei <Ling>"), ("content", "My careful words")])
        .attach("images[]", Attachment::from_data(b"nope".to_vec(), "bad.png"))
        .follow_redirects()
        .await
        .assert_ok()
        .assert_see("My careful words")
        .assert_see("Mei &lt;Ling&gt;")
        .assert_see("aria-describedby=\"images-error\"")
        .assert_see("id=\"images-error\"");

    Ok(())
}

#[laravel::test]
async fn a_filled_honeypot_looks_like_success_but_saves_nothing(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    app.post("/feedback")
        .form([
            ("content", "Buy cheap watches http://spam.test"),
            ("website", "http://spam.test"),
        ])
        .attach("images[]", Attachment::from_data(PNG, "a.png"))
        .await
        .assert_redirect_to("/#feedback")
        .assert_session_has("status", "Your feedback has been submitted.");

    assert_nothing_kept().await
}

#[laravel::test]
async fn the_form_carries_a_hidden_honeypot_field(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_see("name=\"website\"")
        .assert_see("autocomplete=\"off\"")
        .assert_see("tabindex=\"-1\"");
}

#[laravel::test]
async fn a_post_without_the_csrf_token_is_refused(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    app.post("/feedback")
        .header("sec-fetch-site", "cross-site")
        .form([("content", "Forged")])
        .await
        .assert_status(403);

    assert_nothing_kept().await
}

#[laravel::test]
async fn the_home_form_sends_a_csrf_token(app: Application) {
    app.get("/").await.assert_ok().assert_see("name=\"_token\"");
}

#[laravel::test]
async fn the_sixth_post_in_a_minute_gets_a_friendly_page(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    for _ in 0..5 {
        app.post("/feedback")
            .form([("content", "Hello")])
            .await
            .assert_redirect_to("/#feedback");
    }

    app.post("/feedback")
        .form([("content", "Hello again")])
        .await
        .assert_status(429)
        .assert_see("Please wait a minute")
        .assert_see("Ashween Travel");
    assert_eq!(Feedback::query().get().await?.len(), 5);

    app.post("/feedback")
        .with_ip([203, 0, 113, 7])
        .form([("content", "From somewhere else")])
        .await
        .assert_redirect_to("/#feedback");

    app.travel(2.minutes());
    app.post("/feedback")
        .form([("content", "A minute later")])
        .await
        .assert_redirect_to("/#feedback");

    Ok(())
}

#[laravel::test]
async fn approved_feedback_shows_as_cards_with_initials(app: Application) -> laravel::Result<()> {
    let card = create!(Feedback::factory().approved() {
        name: "Mei Ling",
        content: "Lovely trip, great guide",
    })
    .await?;
    create!(Feedback::factory() { name: "Waiting Wendy", content: "Not approved yet" }).await?;
    create!(Feedback::factory().approved().deleted() { name: "Deleted Dan", content: "Removed" }).await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see("id=\"feedbacks\"")
        .assert_see("Mei Ling")
        .assert_see("Lovely trip, great guide")
        .assert_see(&format!("href=\"#feedback-{}\"", card.id))
        .assert_see(&format!("id=\"feedback-{}\"", card.id))
        .assert_see(">ML<")
        .assert_dont_see("ui-avatars")
        .assert_dont_see("Waiting Wendy")
        .assert_dont_see("Deleted Dan");

    Ok(())
}

#[laravel::test]
async fn nothing_is_shown_when_no_feedback_is_approved(app: Application) -> laravel::Result<()> {
    create!(Feedback::factory() { content: "Waiting" }).await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_dont_see("id=\"feedbacks\"")
        .assert_dont_see("Waiting");

    Ok(())
}

#[laravel::test]
async fn feedback_text_is_shown_as_text_never_as_markup(app: Application) -> laravel::Result<()> {
    create!(Feedback::factory().approved() {
        name: "<script>alert('name')</script>",
        content: "<script>alert('content')</script>",
    })
    .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_dont_see_html("<script>alert")
        .assert_see("<script>alert('name')</script>")
        .assert_see("<script>alert('content')</script>");

    Ok(())
}

#[laravel::test]
async fn an_unnamed_card_says_anonymous_in_the_visitors_language(app: Application) -> laravel::Result<()> {
    create!(Feedback::factory().approved() { name: None::<String>, content: "No name given" }).await?;

    app.get("/").await.assert_ok().assert_see("Anonymous");
    app.get("/")
        .with_session(serde_json::json!({ "locale": "ms" }))
        .await
        .assert_see("Tanpa Nama")
        .assert_dont_see(">Anonymous<");
    app.get("/")
        .with_session(serde_json::json!({ "locale": "zh" }))
        .await
        .assert_see("匿名")
        .assert_dont_see(">Anonymous<");

    Ok(())
}

#[laravel::test]
async fn the_pop_up_holds_the_text_and_every_image(app: Application) -> laravel::Result<()> {
    let card = create!(Feedback::factory().approved() {
        name: "Mei Ling",
        content: "See the photos",
        images: vec!["feedback/one.jpg".to_string(), "feedback/two.png".to_string()],
    })
    .await?;

    let html = app.get("/").await.assert_ok().text();
    let dialog = &html[html.find(&format!("id=\"feedback-{}\"", card.id)).expect("the pop-up")..];
    assert!(
        dialog.contains("feedback/one.jpg") && dialog.contains("feedback/two.png"),
        "{dialog}"
    );
    assert!(dialog.contains("role=\"dialog\""));
    assert!(dialog.contains("data-modal-close"));

    Ok(())
}

#[laravel::test]
async fn feedback_goes_from_submitted_to_listed_to_gone(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    let admin = User::factory().admin().create().await?;

    app.post("/feedback")
        .form([("name", "Siti"), ("content", "Wonderful journey")])
        .attach("images[]", Attachment::from_data(PNG, "photo.png"))
        .await
        .assert_redirect_to("/#feedback");
    app.get("/").await.assert_ok().assert_dont_see("Wonderful journey");

    let id = Feedback::query().get().await?[0].id;
    let panel = app.halogen();
    panel
        .call_action::<FeedbackResource, Approve>(id, ())
        .acting_as(&admin)
        .await
        .assert_redirect();
    app.get("/")
        .await
        .assert_ok()
        .assert_see("Wonderful journey")
        .assert_see("Siti")
        .assert_see("feedback/");

    panel
        .call_action::<FeedbackResource, Unapprove>(id, ())
        .acting_as(&admin)
        .await
        .assert_redirect();
    app.get("/").await.assert_ok().assert_dont_see("Wonderful journey");

    Ok(())
}

#[laravel::test]
async fn the_thank_you_message_comes_in_the_visitors_language(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    for (locale, thanks) in [("ms", "Maklum balas anda telah diserahkan."), ("zh", "您的反馈已提交")] {
        app.post("/feedback")
            .with_session(serde_json::json!({ "locale": locale }))
            .form([("content", "Lovely trip")])
            .follow_redirects()
            .await
            .assert_ok()
            .assert_see(thanks)
            .assert_dont_see("Your feedback has been submitted.");
    }

    Ok(())
}

#[laravel::test]
async fn validation_messages_come_in_the_visitors_language(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    let cases = [
        (
            "ms",
            "Ruangan kandungan diperlukan.",
            "Imej mestilah fail JPEG, PNG, WebP atau GIF.",
        ),
        ("zh", "内容 为必填项。", "图片必须是 JPEG、PNG、WebP 或 GIF 文件。"),
    ];
    for (locale, required, wrong_type) in cases {
        app.post("/feedback")
            .with_session(serde_json::json!({ "locale": locale }))
            .from("/")
            .form([("content", "")])
            .await
            .assert_invalid_messages(&[("content", required)]);
        app.post("/feedback")
            .with_session(serde_json::json!({ "locale": locale }))
            .from("/")
            .form([("content", "Words")])
            .attach("images[]", Attachment::from_data(b"nope".to_vec(), "bad.png"))
            .await
            .assert_invalid_messages(&[("images", wrong_type)]);
    }

    Ok(())
}

#[laravel::test]
async fn the_slow_down_page_comes_in_the_visitors_language(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    for _ in 0..5 {
        app.post("/feedback")
            .form([("content", "Hello")])
            .await
            .assert_redirect();
    }
    app.post("/feedback")
        .with_session(serde_json::json!({ "locale": "ms" }))
        .form([("content", "Hello")])
        .await
        .assert_status(429)
        .assert_see("Sila perlahankan")
        .assert_dont_see("Please slow down");

    Ok(())
}
