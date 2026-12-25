pub mod bookings;
mod feedback;
mod flights;
mod highlights;
mod packages;
mod tours;
mod users;

pub use bookings::{BookingGuestResource, BookingResource, GuestsRelationManager};
pub use feedback::FeedbackResource;
pub use flights::FlightResource;
pub use highlights::HighlightResource;
pub use packages::{PackageFlightResource, PackagePriceResource, PackageResource};
pub use tours::TourResource;
pub use users::UserResource;
