//! The dashboard counts the bookings with a balance to pay and the money received this month in Malaysia. A customer
//! sees the count of their own bookings, and nothing of other people's.

use app::admin::dashboard::{AdminDashboard, Overview};
use app::models::{Booking, BookingGuest, PackagePrice, Payment, PaymentKind, Role, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

async fn booking(customer: Option<&User>, guests: usize) -> laravel::Result<Booking> {
    let price = PackagePrice::factory().create().await?;
    let booking = match customer {
        Some(customer) => {
            create!(Booking::factory() { package_id: price.package_id, customer_id: customer.id }).await?
        }
        None => create!(Booking::factory() { package_id: price.package_id }).await?,
    };
    for _ in 0..guests {
        create!(BookingGuest::factory() { booking: &booking, package_price: &price, price_sen: 100_000 }).await?;
    }

    Ok(booking)
}

async fn paid(booking: &Booking, amount: u32, at: &str) -> laravel::Result<()> {
    create!(Payment::factory() {
        booking: booking,
        kind: PaymentKind::Deposit,
        amount_sen: amount,
        paid_at: at.parse::<Timestamp>().unwrap(),
    })
    .await?;

    Ok(())
}

async fn stats(app: &Application, user: &User) -> Vec<(String, String)> {
    let page = app.halogen().page::<AdminDashboard>().acting_as(user).await;
    let overview = page.assert_halogen().widget_data::<Overview>().await;

    overview
        .stats
        .iter()
        .map(|stat| (stat.label.clone(), stat.value.to_string().trim_matches('"').to_string()))
        .collect()
}

fn stat<'a>(stats: &'a [(String, String)], label: &str) -> Option<&'a str> {
    stats
        .iter()
        .find(|(name, _)| name == label)
        .map(|(_, value)| value.as_str())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_manager_sees_the_balances_to_pay_and_the_money_received_this_month_in_malaysia(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to("2031-02-15T04:00:00Z".parse::<Timestamp>().unwrap());
    let manager = User::factory().role(Role::Manager).create().await?;

    let unpaid = booking(None, 2).await?;
    let part = booking(None, 2).await?;
    let full = booking(None, 1).await?;
    let deleted = create!(Booking::factory().deleted() { package_id: unpaid.package_id }).await?;
    let _ = (&unpaid, &deleted);
    // The first moment of February in Malaysia, the last of it, and the first of March.
    paid(&part, 40_000, "2031-01-31T16:00:00Z").await?;
    paid(&full, 100_000, "2031-02-28T15:59:59Z").await?;
    paid(&full, 7_000, "2031-02-28T16:00:00Z").await?;
    paid(&full, 5_000, "2031-01-31T15:59:59Z").await?;
    let wrong = create!(Payment::factory().deleted() { booking: &part, amount_sen: 999_999_u32, paid_at: "2031-02-10T00:00:00Z".parse::<Timestamp>().unwrap() }).await?;
    let _ = wrong;

    let seen = stats(&app, &manager).await;

    assert_eq!(
        stat(&seen, "Bookings with a balance to pay"),
        Some("2"),
        "{seen:?}: two unpaid or part paid"
    );
    assert_eq!(stat(&seen, "Received this month"), Some("RM 1,400"), "{seen:?}");
    assert_eq!(stat(&seen, "Your bookings"), None);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_customer_sees_the_count_of_their_own_bookings_and_no_money(app: Application) -> laravel::Result<()> {
    let (me, other) = (
        User::factory().role(Role::Customer).create().await?,
        User::factory().role(Role::Customer).create().await?,
    );
    booking(Some(&me), 1).await?;
    booking(Some(&me), 1).await?;
    booking(Some(&other), 1).await?;
    create!(Booking::factory().deleted() { customer_id: me.id }).await?;

    let seen = stats(&app, &me).await;

    assert_eq!(stat(&seen, "Your bookings"), Some("2"), "{seen:?}");
    assert_eq!(stat(&seen, "Received this month"), None, "{seen:?}");
    assert_eq!(stat(&seen, "Bookings with a balance to pay"), None, "{seen:?}");
    assert!(
        stat(&seen, "Active tours").is_some(),
        "a customer still sees the active tours"
    );

    Ok(())
}

#[laravel::test]
async fn without_the_switch_the_dashboard_counts_nothing_of_bookings(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    let seen = stats(&app, &admin).await;

    let labels: Vec<_> = seen.iter().map(|(label, _)| label.as_str()).collect();
    assert_eq!(labels, ["Active tours", "All tours", "Feedback waiting for approval"]);

    Ok(())
}
