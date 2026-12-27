pub mod actions;
pub mod activity;
pub mod booking_actions;
pub mod dashboard;
pub mod pages;
mod public_images;
pub mod resources;

use halogen::Panel;
use laravel::context;
use laravel::http::{Next, Request, Response, middleware};

use crate::config::Features;
use crate::demo::limits::refuse_limited_requests;
use crate::demo::notice::keep_panel_out_of_search;
use crate::demo::panel::DemoPlugin;
use crate::models::{Setting, User};
use crate::policies::AdminPolicy;

/// Reads what a new tour starts with, so the create form, which can't wait for the database, knows it.
#[middleware]
async fn share_tour_defaults(request: Request, next: Next) -> laravel::Result<Response> {
    let setting = Setting::current().await?;
    context::add(
        "tour_defaults",
        (
            setting.default_tour_days,
            setting.default_tour_nights,
            setting.default_tour_active,
        ),
    );

    Ok(next.run(request).await)
}

/// The screens that exist only with `AGENCY_FEATURES`, and the addresses under each, which are a 404 without it.
const AGENCY_SCREENS: [&str; 3] = ["/admin/users", "/admin/bookings", "/admin/booking-guests"];

/// Without `AGENCY_FEATURES` the Users and Bookings screens do not exist, so every address under them is a 404. The
/// policy refuses too, but a refused save only goes back to the page that sent it.
#[middleware]
async fn hide_agency_screens(request: Request, next: Next) -> laravel::Result<Response> {
    if !Features::agency() && AGENCY_SCREENS.iter().any(|screen| request.path().starts_with(screen)) {
        return Err(laravel::abort(404));
    }

    Ok(next.run(request).await)
}

pub fn panel() -> Panel<User> {
    Panel::new(AdminPolicy::view_panel)
        .renderer::<halogen_react::React>()
        .favicon("/favicon.ico")
        .password_reset()
        .middleware(share_tour_defaults)
        .middleware(hide_agency_screens)
        .middleware(refuse_limited_requests)
        .middleware(keep_panel_out_of_search)
        // Uploads wait here until they are saved. The default disk is the public bucket in production.
        .files_disk("local")
        .dashboard::<dashboard::AdminDashboard>()
        .plugin::<public_images::PublicImagesPlugin>()
        .plugin::<DemoPlugin>()
        .plugin::<activity::ActivityPlugin>()
        .page::<pages::SettingsPage>()
        .profile::<pages::ProfilePage>()
        .resource::<resources::TourResource>()
        .resource::<resources::PackageResource>()
        .resource::<resources::FlightResource>()
        .resource::<resources::BookingResource>()
        .resource::<resources::BookingGuestResource>()
        .resource::<resources::FeedbackResource>()
        .resource::<resources::HighlightResource>()
        .resource::<resources::PackagePriceResource>()
        .resource::<resources::PackageFlightResource>()
        .resource::<resources::UserResource>()
}
