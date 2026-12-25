use halogen::widgets::{ListUrl, Stat, StatsOverviewWidget, Widget, Widgets};
use halogen::{Dashboard, Icon, PanelPage};
use laravel::time::ToSpan;

use laravel::db;

use crate::admin::resources::bookings::in_state;
use crate::admin::resources::{BookingResource, FeedbackResource, PackageResource, TourResource};
use crate::models::{Action, Area, Booking, Feedback, Money, Package, Tour, User};

/// The panel's home page: what is on the site, and what waits for an admin.
pub struct AdminDashboard;

impl PanelPage for AdminDashboard {
    type User = User;
    const SLUG: &'static str = "";
}

impl Dashboard for AdminDashboard {
    type Filters = ();

    fn widgets(widgets: Widgets<User>) -> Widgets<User> {
        widgets.add_with::<Overview>(|widget| widget.eager())
    }
}

/// Tours on the site, all tours, and the feedback that waits for approval. Deleted rows count for none of them. A
/// user sees the counts of what they may list, and the tours they reach: a customer counts the active ones alone.
#[derive(halogen::widgets::Widget)]
pub struct Overview;

impl Widget for Overview {
    type User = User;
    type Filters = ();
    type Content = StatsOverviewWidget;

    async fn content(context: &halogen::widgets::Context<'_, Self>) -> laravel::Result<StatsOverviewWidget> {
        let user = context.user();
        let tours = || context.scope(Tour::query().filter(Tour::deleted_at.is_null()));
        let waiting = Feedback::query().filter(Feedback::deleted_at.is_null() & Feedback::is_listed.eq(false));
        let mut stats = Vec::new();

        if user.may(Area::Tours, Action::List) {
            stats.push(
                Stat::of(tours().filter(Tour::is_active.eq(true)))
                    .label("Active tours")
                    .count()
                    .await?
                    .icon(Icon::MapPin)
                    .url(ListUrl::<TourResource>::new().filter(Tour::is_active, "true").url()?),
            );
        }
        if user.may(Area::Tours, Action::SeeHidden) {
            stats.push(
                Stat::of(tours())
                    .label("All tours")
                    .count()
                    .await?
                    .icon(Icon::Map)
                    .url(ListUrl::<TourResource>::new().url()?),
            );
        }
        if user.may(Area::Feedback, Action::List) {
            stats.push(
                Stat::of(waiting)
                    .label("Feedback waiting for approval")
                    .count()
                    .await?
                    .icon(Icon::MessageSquare)
                    .url(
                        ListUrl::<FeedbackResource>::new()
                            .filter(Feedback::is_listed, "false")
                            .url()?,
                    ),
            );
        }

        if user.may(Area::Packages, Action::SeeHidden) {
            let today = Package::today();
            let soon = Package::query().filter(
                Package::deleted_at.is_null()
                    & Package::is_active.eq(true)
                    & Package::departs_on.between(today, today.saturating_add(30.days())),
            );
            stats.push(
                Stat::of(soon)
                    .label("Departures in the next 30 days")
                    .count()
                    .await?
                    .icon(Icon::Plane)
                    .url(ListUrl::<PackageResource>::new().url()?),
            );
        }

        if user.may(Area::Bookings, Action::List) {
            let bookings = || Booking::query().filter(Booking::deleted_at.is_null());
            if user.may(Area::Bookings, Action::SeeHidden) {
                stats.push(
                    Stat::of(in_state(bookings(), "balance"))
                        .label("Bookings with a balance to pay")
                        .count()
                        .await?
                        .icon(Icon::Ticket)
                        .url(ListUrl::<BookingResource>::new().url()?),
                );
            } else {
                stats.push(
                    Stat::of(Booking::reachable_by(bookings(), Some(user)))
                        .label("Your bookings")
                        .count()
                        .await?
                        .icon(Icon::Ticket)
                        .url(ListUrl::<BookingResource>::new().url()?),
                );
            }
        }
        if user.may(Area::Payments, Action::List) {
            stats.push(Stat::new("Received this month", received_this_month().await?.to_string()).icon(Icon::Banknote));
        }

        Ok(StatsOverviewWidget::new(stats))
    }
}

/// The money received this month in Malaysia: the payments that were not deleted and were paid from the first of the
/// month, midnight there, up to the first of the next.
async fn received_this_month() -> laravel::Result<Money> {
    let first = Package::today().first_of_month();
    let (from, to) = (
        first.in_tz("Asia/Kuala_Lumpur")?.timestamp(),
        first.saturating_add(1.month()).in_tz("Asia/Kuala_Lumpur")?.timestamp(),
    );
    let row = db::query!(
        "SELECT CAST(COALESCE(SUM(amount_sen), 0) AS UNSIGNED) AS total FROM payments \
         WHERE deleted_at IS NULL AND paid_at >= {from} AND paid_at < {to}"
    )
    .select_one()
    .await?
    .ok_or_else(|| laravel::Error::msg("the sum of the payments has no row"))?;
    let total: u64 = row.try_get("total")?;

    Ok(Money::from_sen(u32::try_from(total).unwrap_or(u32::MAX)))
}
