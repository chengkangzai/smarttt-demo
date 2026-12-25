use laravel::http::{Next, Request, Response, header, middleware};
use laravel::lang;

use crate::config::Features;
use crate::demo::reset;

/// What every public page and the panel say: this is a demo, changes are public, and when it was last reset.
/// `None` outside the demo, and before the first reset.
pub async fn text() -> laravel::Result<Option<String>> {
    if !Features::demo() {
        return Ok(None);
    }
    let Some(last) = reset::last_reset().await? else {
        return Ok(None);
    };
    let date = last.to_string()[..10].to_string();

    Ok(Some(lang::get!(
        "This is a demo. Changes you make are public. The sample content was last reset on :date.",
        date = date
    )))
}

/// Asks search engines to skip the panel, whose pages carry no `meta` tag of ours.
#[middleware]
pub async fn keep_panel_out_of_search(request: Request, next: Next) -> laravel::Result<Response> {
    let mut response = next.run(request).await;
    if Features::demo() {
        response.headers_mut().insert(
            header::HeaderName::from_static("x-robots-tag"),
            "noindex".parse().unwrap(),
        );
    }

    Ok(response)
}
