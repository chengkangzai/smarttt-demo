pub mod actions;
pub mod activity;
pub mod booking_actions;
pub mod dashboard;
pub mod pages;
pub mod resources;

use halogen::Panel;
use laravel::context;
use laravel::http::{Next, Request, Response, middleware};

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

pub fn panel() -> Panel<User> {
    Panel::new(AdminPolicy::view_panel)
        .renderer::<halogen_react::React>()
        .password_reset()
        .middleware(share_tour_defaults)
        .middleware(refuse_limited_requests)
        .middleware(keep_panel_out_of_search)
        // Uploads wait here until they are saved.
        .files_disk("local")
        .dashboard::<dashboard::AdminDashboard>()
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
