//! What the demo forbids, decided here and nowhere else. Each limit is enforced on the server, so a request that
//! skips the page is refused like a click, and the page hides what the server would refuse.
//!
//! - No file is uploaded anywhere: not by the panel's upload route, a CSV import, or the public feedback form.
//! - Users are not changed: no create, edit, delete, restore or bulk action; no profile name or password; no
//!   password reset.
//! - The site name, contact details and social links are read-only.

use laravel::db;
use laravel::http::{Next, Request, Response, middleware};

use crate::config::Features;
use crate::models::{Tour, User};

/// Where the panel lives, as `Panel::new` mounts it.
const PANEL: &str = "/admin";

/// Said wherever the demo refuses something.
pub const MESSAGE: &str = "The demo doesn't allow this.";

/// The status that the demo answers a request with, if it refuses the request. These are the panel's routes that take
/// a file or change a user. Halogen's own routes are refused here, since they are not ours to edit.
fn refusal(method: &str, path: &str) -> Option<u16> {
    let panel = path.strip_prefix(PANEL)?;
    let reads = matches!(method, "GET" | "HEAD");
    let under = |address: &str| panel == address || panel.starts_with(&format!("{address}/"));

    if under("/forgot-password") || under("/reset-password") {
        // There is no password reset, so there is no page for it.
        Some(404)
    } else if under("/uploads")
        || (!reads && (under("/password") || under("/profile") || under("/users")))
        // A CSV import takes a file.
        || (method == "POST" && panel.split('/').any(|segment| segment == "imports"))
    {
        Some(403)
    } else {
        None
    }
}

#[middleware]
pub async fn refuse_limited_requests(request: Request, next: Next) -> laravel::Result<Response> {
    if Features::demo()
        && let Some(status) = refusal(request.method().as_str(), request.path())
    {
        return Err(laravel::abort(status));
    }

    Ok(next.run(request).await)
}

/// Whether the user may upload a file, which nobody may in the demo. The panel's file fields ask it, so they are
/// hidden, not required and never written.
pub fn may_upload(_user: &User) -> bool {
    !Features::demo()
}

/// The photo and itinerary that a new tour takes in the demo, since it can't have its own: those of a sample tour.
pub async fn sample_files() -> laravel::Result<(String, String)> {
    let tour = Tour::query()
        .filter(Tour::thumbnail_path.is_not_null() & Tour::itinerary_path.is_not_null())
        .order_by(db::random())
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("The demo has no sample tour to take a photo and itinerary from."))?;

    Ok((
        tour.thumbnail_path.unwrap_or_default(),
        tour.itinerary_path.unwrap_or_default(),
    ))
}
