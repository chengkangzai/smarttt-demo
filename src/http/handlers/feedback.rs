use laravel::http::UploadedFile;
use laravel::lang;
use laravel::model::create;
use laravel::prelude::*;
use laravel::storage;
use laravel::validation::InvalidInput;

use crate::config::Features;
use crate::models::Feedback;

#[laravel::input]
#[validate(anyone)]
pub struct NewFeedback {
    #[validate(max_length(255))]
    name: Option<String>,
    #[validate(required, max_length(5000))]
    content: String,
    #[validate(
        max_items(5).message("You can send up to 5 images."),
        mimes("jpg", "png", "webp", "gif").message("Images must be JPEG, PNG, WebP or GIF files."),
        max_kilobytes(5120).message("Each image must be 5 MB or smaller."),
        label = "images"
    )]
    #[serde(default)]
    images: Vec<UploadedFile>,
    /// Hidden from people; bots fill it in.
    website: Option<String>,
}

pub async fn store(Valid(form): Valid<NewFeedback>) -> laravel::Result<Redirect> {
    if form.website.is_some() {
        return Ok(thanks());
    }
    if Features::demo() && !form.images.is_empty() {
        let mut errors = InvalidInput::new();
        errors.add("images", "The demo doesn't take images.");
        return Err(errors.into());
    }

    let mut images = Vec::new();
    for image in &form.images {
        match image.store("feedback").disk("public").await {
            Ok(path) => images.push(path),
            Err(error) => {
                discard(&images).await;
                return Err(error);
            }
        }
    }

    let saved = create!(Feedback {
        name: form.name,
        content: form.content,
        images: images.clone(),
    })
    .await;
    if let Err(error) = saved {
        discard(&images).await;
        return Err(error);
    }

    Ok(thanks())
}

fn thanks() -> Redirect {
    Redirect::to("/#feedback").with("status", lang::get!("Your feedback has been submitted."))
}

/// Removes files whose feedback row was never saved.
async fn discard(paths: &[String]) {
    let Ok(disk) = storage::disk("public") else {
        return;
    };
    for path in paths {
        let _ = disk.delete(path).await;
    }
}
