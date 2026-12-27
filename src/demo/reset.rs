use std::path::{Path, PathBuf};

use laravel::console::{Console, command};
use laravel::db::{self, values};
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::config::Features;
use crate::console::content_import::{
    import_bookings, import_feedback, import_highlights, import_packages, import_settings, import_tours, read_export,
    upload_files,
};
use crate::models::Package;

/// Where the sample content, its photos and its itineraries are.
pub const CONTENT_DIR: &str = "database/demo";

/// When the sample content was last put back, or `None` if it never was.
pub async fn last_reset() -> laravel::Result<Option<Timestamp>> {
    db::table("demo_resets").max("reset_at").await
}

/// Whether a visitor's page view should put the sample content back: it never was, or 30 days have passed.
pub async fn is_due() -> laravel::Result<bool> {
    Ok(match last_reset().await? {
        None => true,
        Some(last) => last.plus(30.days()).is_past(),
    })
}

/// Puts the sample content in `dir` back, replacing every tour, highlight, departure, flight, booking, payment, feedback entry,
/// setting, user and entry of the activity log, and signs everyone out. A departure's days count from today in Malaysia. It deletes data, so both safety checks run before it touches anything: the site must be the
/// demo, and a database that holds content must have a record of an earlier reset.
pub async fn run(dir: &Path) -> laravel::Result<usize> {
    if !Features::demo() {
        return Err(laravel::Error::msg(
            "demo:reset deletes the site's content, so it runs only when DEMO_MODE is on.",
        ));
    }
    if last_reset().await?.is_none() && holds_content().await? {
        return Err(laravel::Error::msg(
            "This database holds tours, feedback or users but no record of an earlier demo reset, so it is not a \
             demo database. Nothing was deleted.",
        ));
    }

    let (export, files) = read_export(dir, dir).await?;
    upload_files(dir, &files).await?;

    db::transaction(async |_| {
        // What refers to a row goes before it: the payments of a booking, its guests and the booking, which refer to
        // prices, packages and users; then the links of a package to its flights, the prices and the packages, then
        // the flights and the tours that those packages needed.
        for table in [
            // The log goes first: its entries point to the users, and the demo's history starts over with its content.
            "activity_log",
            "payments",
            "booking_guests",
            "bookings",
            "flight_package",
            "package_prices",
            "packages",
            "flights",
            "highlights",
            "tours",
            "feedback",
            "settings",
            "users",
            "sessions",
        ] {
            db::table(table).delete().await?;
        }

        import_tours(&export.tours).await?;
        import_highlights(&export.tours).await?;
        import_packages(&export.tours, Package::today()).await?;
        import_feedback(&export.feedback).await?;
        import_settings(&export.settings).await?;

        let now = laravel::now().timestamp();
        for user in &export.users {
            // "!" is no hash, so no password matches it: the demo accounts are entered with their buttons only.
            db::table("users")
                .insert(values! {
                    name: &user.name,
                    email: &user.email,
                    email_verified_at: now,
                    password: "!",
                    role: &user.role,
                    created_at: now,
                    updated_at: now,
                })
                .await?;
        }
        import_bookings(&export.bookings).await?;
        db::table("demo_resets").insert(values! { reset_at: now }).await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(export.tours.len())
}

async fn holds_content() -> laravel::Result<bool> {
    for table in ["tours", "feedback", "users"] {
        if db::table(table).exists().await? {
            return Ok(true);
        }
    }

    Ok(false)
}

/// Put the demo's sample content back.
#[command("demo:reset")]
pub async fn demo_reset(
    /// The directory holding content.json, its photos and its itineraries.
    #[arg(long, default_value = "database/demo")]
    path: PathBuf,
    console: &mut Console,
) -> laravel::Result<()> {
    let tours = run(&path).await?;
    console.line(format!("Demo reset: {tours} tours."));

    Ok(())
}
