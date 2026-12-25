use std::path::Path;

use app::admin::resources::TourResource;
use app::models::{Tour, User};
use halogen::testing::prelude::*;
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;

const MEGABYTE: usize = 1024 * 1024;

/// The first bytes that each format starts with, followed by filler. The server reads a file's content, not its name.
fn file(name: &str, magic: &[u8], size: usize) -> Attachment {
    let mut bytes = magic.to_vec();
    bytes.resize(size.max(magic.len()), 0);

    Attachment::from_data(bytes, name)
}

fn pdf(size: usize) -> Attachment {
    file("itinerary.pdf", b"%PDF-1.4\n", size)
}

async fn png(size: usize) -> Attachment {
    let image = Attachment::fake_image("photo.png", 64, 64);
    let mut bytes = image.read(Path::new(".")).await.expect("the fake image").to_vec();
    bytes.resize(size.max(bytes.len()), 0);

    Attachment::from_data(bytes, "photo.png")
}

#[laravel::test]
async fn a_photo_and_an_itinerary_are_stored_on_the_public_disk(app: Application) -> laravel::Result<()> {
    let public = storage::fake("public")?;
    let admin = User::factory().admin().create().await?;
    let tour = Tour::factory().create().await?;
    let panel = app.halogen();

    let edit = panel
        .edit::<TourResource>(tour.id)
        .acting_as(&admin)
        .await
        .assert_halogen()
        .resource::<TourResource>();
    let photo = panel
        .edit_upload::<TourResource>(tour.id, Tour::thumbnail_path, png(2 * MEGABYTE).await)
        .acting_as(&admin)
        .await;
    let itinerary = panel
        .edit_upload::<TourResource>(tour.id, Tour::itinerary_path, pdf(MEGABYTE))
        .acting_as(&admin)
        .with_cookies_from(&photo)
        .await;
    let (photo_token, itinerary_token) = (photo.assert_upload_token(), itinerary.assert_upload_token());

    panel
        .update::<TourResource>(
            tour.id,
            edit.submitted()
                .set(Tour::thumbnail_path, Some(photo_token))
                .set(Tour::itinerary_path, Some(itinerary_token)),
        )
        .acting_as(&admin)
        .with_cookies_from(&photo)
        .await
        .assert_redirect_contains("/edit");

    let saved = Tour::find_or_fail(tour.id).await?;
    let thumbnail = saved.thumbnail_path.expect("the photo's path");
    let itinerary = saved.itinerary_path.expect("the itinerary's path");
    assert!(thumbnail.starts_with("tours/thumbnails/"), "{thumbnail}");
    assert!(itinerary.starts_with("tours/itineraries/"), "{itinerary}");
    public.assert_exists(&thumbnail).await;
    public.assert_exists(&itinerary).await;
    Ok(())
}

#[laravel::test]
async fn jpeg_png_and_webp_photos_are_taken(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    let admin = User::factory().admin().create().await?;
    let tour = Tour::factory().create().await?;
    let jpeg = file(
        "photo.jpg",
        &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F', 0],
        2048,
    );
    let webp = file("photo.webp", b"RIFF\x00\x10\x00\x00WEBPVP8 ", 2048);

    for photo in [jpeg, webp, png(2048).await] {
        app.halogen()
            .edit_upload::<TourResource>(tour.id, Tour::thumbnail_path, photo)
            .acting_as(&admin)
            .await
            .assert_upload_token();
    }
    Ok(())
}

#[laravel::test]
async fn files_of_the_wrong_kind_or_size_are_refused(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    let admin = User::factory().admin().create().await?;
    let tour = Tour::factory().create().await?;
    let panel = app.halogen();
    let gif = file("photo.gif", b"GIF89a", 2048);
    let text = file("notes.txt", b"just some words", 64);
    let renamed_pdf = file("photo.png", b"%PDF-1.4\n", 2048);
    let renamed_png = png(2048).await;

    for photo in [
        text.clone(),
        gif,
        renamed_pdf,
        pdf(2048),
        png(5 * MEGABYTE + 1024).await,
    ] {
        panel
            .edit_upload::<TourResource>(tour.id, Tour::thumbnail_path, photo)
            .acting_as(&admin)
            .await
            .assert_upload_invalid();
    }
    for itinerary in [text, renamed_png.named("itinerary.pdf"), pdf(10 * MEGABYTE + 1024)] {
        panel
            .edit_upload::<TourResource>(tour.id, Tour::itinerary_path, itinerary)
            .acting_as(&admin)
            .await
            .assert_upload_invalid();
    }
    Ok(())
}
