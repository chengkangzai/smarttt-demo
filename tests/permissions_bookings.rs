//! What each role may do with bookings and payments, by screen and by a request that skips the screen. A customer
//! reaches their own bookings through one query, which the list, the page, the search, the filters and the dashboard
//! share, and never another customer's, however they ask.

use app::admin::booking_actions::{DeleteLatestPayment, RecordBalance, RecordDeposit, RecordFull, RestoreBooking};
use app::admin::dashboard::{AdminDashboard, Overview};
use app::admin::resources::{BookingGuestResource, BookingResource};
use app::models::{Booking, BookingGuest, Package, PackagePrice, Payment, PaymentKind, PaymentMethod, Role, User};
use halogen::action::{DeleteAction, DeleteBulkAction};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};

fn listed(props: &Map<String, Value>) -> Vec<u64> {
    let mut ids: Vec<u64> = props["records"]["data"]
        .as_array()
        .expect("the records")
        .iter()
        .filter_map(|record| record["id"].as_u64())
        .collect();
    ids.sort();
    ids
}

async fn user(role: Role) -> laravel::Result<User> {
    User::factory().role(role).create().await
}

/// A booking of two guests at RM 1,000, for `customer`.
async fn booking_for(customer: Option<&User>) -> laravel::Result<Booking> {
    let package = Package::factory().create().await?;
    let price = create!(PackagePrice::factory() { package: &package, price_sen: 100_000, seats: 50 }).await?;
    let booking = match customer {
        Some(customer) => create!(Booking::factory() { package: &package, customer_id: customer.id }).await?,
        None => create!(Booking::factory() { package: &package }).await?,
    };
    for name in ["Lim Wei Jie", "Siti Aminah"] {
        create!(BookingGuest::factory() { booking: &booking, package_price: &price, name, price_sen: 100_000 }).await?;
    }

    Ok(booking)
}

async fn paid(booking: &Booking, kind: PaymentKind, amount: u32) -> laravel::Result<Payment> {
    create!(Payment::factory() { booking: booking, kind, amount_sen: amount, method: PaymentMethod::Cash }).await
}

fn status(response: &laravel::testing::TestResponse) -> u16 {
    response.status().as_u16()
}

async fn gone(booking: &Booking) -> laravel::Result<bool> {
    Ok(Booking::find_or_fail(booking.id).await?.deleted_at.is_some())
}

fn form(booking: &Booking) -> Value {
    json!({"contact_name": "Tan Mei Ling", "contact_phone": "+60 3-5550 0100", "notes": "Edited", "id": booking.id})
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn every_role_may_what_the_table_says_of_a_booking_by_screen_and_by_direct_request(
    app: Application,
) -> laravel::Result<()> {
    // role, may list+view, create, update, delete, restore
    let table = [
        (Role::SuperAdmin, true, true, true, true, true),
        (Role::Manager, true, true, true, true, true),
        (Role::Staff, true, true, true, false, false),
        (Role::Customer, true, true, false, false, false),
    ];

    for (role, reads, creates, updates, deletes, restores) in table {
        let who = user(role).await?;
        let own = booking_for(Some(&who)).await?;
        let words = format!("{role:?}");

        assert_eq!(
            status(&app.halogen().index::<BookingResource>().acting_as(&who).await) == 200,
            reads,
            "{words} list"
        );
        assert_eq!(
            status(&app.halogen().show::<BookingResource>(own.id).acting_as(&who).await) == 200,
            reads,
            "{words} view"
        );
        assert_eq!(
            status(&app.halogen().create::<BookingResource>().acting_as(&who).await) == 200,
            creates,
            "{words} create page"
        );
        assert_eq!(
            status(&app.halogen().edit::<BookingResource>(own.id).acting_as(&who).await) == 200,
            updates,
            "{words} edit page"
        );

        app.halogen()
            .update_raw::<BookingResource>(own.id, form(&own))
            .acting_as(&who)
            .await;
        let edited = Booking::find_or_fail(own.id).await?.contact_name == "Tan Mei Ling";
        assert_eq!(edited, updates, "{words} update by a direct request");

        let guest = BookingGuest::query()
            .filter(BookingGuest::booking_id.eq(own.id))
            .first()
            .await?
            .unwrap();
        app.halogen()
            .update_raw::<BookingGuestResource>(guest.id, json!({"name": "Renamed"}))
            .acting_as(&who)
            .await;
        let renamed = BookingGuest::find_or_fail(guest.id).await?.name == "Renamed";
        assert_eq!(renamed, updates, "{words} renames a guest");

        app.halogen()
            .call_action::<BookingResource, DeleteAction>(own.id, ())
            .acting_as(&who)
            .await;
        assert_eq!(gone(&own).await?, deletes, "{words} delete");

        let trashed = create!(Booking::factory().deleted() { customer_id: who.id }).await?;
        app.halogen()
            .call_action::<BookingResource, RestoreBooking>(trashed.id, ())
            .acting_as(&who)
            .await;
        assert_eq!(!gone(&trashed).await?, restores, "{words} restore");

        let (one, two) = (booking_for(Some(&who)).await?, booking_for(Some(&who)).await?);
        app.halogen()
            .call_bulk_action::<BookingResource, DeleteBulkAction>([one.id, two.id], ())
            .acting_as(&who)
            .await;
        assert_eq!(gone(&one).await? && gone(&two).await?, deletes, "{words} bulk delete");
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_booking_made_through_the_form_needs_the_create_right(app: Application) -> laravel::Result<()> {
    let guest = User::factory().create().await?;

    let response = app.halogen().create::<BookingResource>().acting_as(&guest).await;

    assert!(
        [403, 404].contains(&status(&response)),
        "a user without a role: {}",
        status(&response)
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn payments_are_recorded_by_staff_and_up_and_deleted_by_managers(app: Application) -> laravel::Result<()> {
    for (role, records, deletes) in [
        (Role::SuperAdmin, true, true),
        (Role::Manager, true, true),
        (Role::Staff, true, false),
        (Role::Customer, false, false),
    ] {
        let who = user(role).await?;
        let words = format!("{role:?}");

        let booking = booking_for(Some(&who)).await?;
        app.halogen()
            .call_action::<BookingResource, RecordDeposit>(
                booking.id,
                app::admin::booking_actions::PaymentInput {
                    method: PaymentMethod::Cash,
                    card_last_four: None,
                    paid_at: None,
                },
            )
            .acting_as(&who)
            .await;
        assert_eq!(
            Payment::query()
                .filter(Payment::booking_id.eq(booking.id))
                .count()
                .await?
                == 1,
            records,
            "{words} records"
        );

        let booking = booking_for(Some(&who)).await?;
        let payment = paid(&booking, PaymentKind::Full, 200_000).await?;
        app.halogen()
            .call_action::<BookingResource, DeleteLatestPayment>(booking.id, ())
            .acting_as(&who)
            .await;
        let removed = Payment::find_or_fail(payment.id).await?.deleted_at.is_some();
        assert_eq!(removed, deletes, "{words} deletes a payment");
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_customer_sees_their_own_bookings_alone_in_every_way_of_asking(app: Application) -> laravel::Result<()> {
    let (me, other) = (user(Role::Customer).await?, user(Role::Customer).await?);
    let mine = booking_for(Some(&me)).await?;
    let theirs = booking_for(Some(&other)).await?;
    let nobodys = booking_for(None).await?;
    let my_deleted = create!(Booking::factory().deleted() { customer_id: me.id }).await?;
    let theirs_by_name = create!(Booking::factory() { customer_id: other.id, contact_name: "Penang Family" }).await?;
    let _ = (&nobodys, &my_deleted);

    let page = app
        .halogen()
        .index::<BookingResource>()
        .acting_as(&me)
        .await
        .assert_halogen();
    assert_eq!(listed(&page.page().props), [mine.id], "the list");

    for request in [
        app.halogen().search("Penang"),
        app.halogen().search("Lim Wei Jie"),
        app.halogen().search(&theirs.number()),
        app.halogen().search(&theirs.id.to_string()),
        app.halogen().filter_named("trashed", "1"),
        app.halogen().filter_named("trashed", "0"),
        app.halogen().filter_named("state", "unpaid"),
        app.halogen().filter_named("tour", theirs.package_id.to_string()),
    ] {
        let page = request.index::<BookingResource>().acting_as(&me).await.assert_halogen();
        let ids = listed(&page.page().props);
        assert!(
            ids.iter().all(|id| *id == mine.id),
            "a customer got {ids:?} for a search or a filter, but their own is {}",
            mine.id
        );
    }
    let _ = theirs_by_name;

    let page = app.halogen().show::<BookingResource>(mine.id).acting_as(&me).await;
    assert_eq!(status(&page), 200);
    for hidden in [&theirs, &nobodys, &my_deleted] {
        for response in [
            app.halogen().show::<BookingResource>(hidden.id).acting_as(&me).await,
            app.halogen().edit::<BookingResource>(hidden.id).acting_as(&me).await,
        ] {
            assert_eq!(status(&response), 404, "booking {}", hidden.id);
        }
    }

    // Their own is the count of the dashboard, too.
    let dashboard = app
        .halogen()
        .page::<AdminDashboard>()
        .acting_as(&me)
        .await
        .assert_halogen();
    let overview = dashboard.widget_data::<Overview>().await;
    let own = overview
        .stats
        .iter()
        .find(|stat| stat.label == "Your bookings")
        .expect("a customer's count");
    assert_eq!(own.value.to_string().trim_matches('"'), "1");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_customer_cannot_touch_another_customers_booking_by_a_direct_request(
    app: Application,
) -> laravel::Result<()> {
    let (me, other) = (user(Role::Customer).await?, user(Role::Customer).await?);
    let theirs = booking_for(Some(&other)).await?;
    let their_guest = BookingGuest::query().first().await?.unwrap();

    app.halogen()
        .update_raw::<BookingResource>(theirs.id, form(&theirs))
        .acting_as(&me)
        .await;
    app.halogen()
        .call_action::<BookingResource, DeleteAction>(theirs.id, ())
        .acting_as(&me)
        .await;
    app.halogen()
        .call_action::<BookingResource, RecordFull>(
            theirs.id,
            app::admin::booking_actions::PaymentInput {
                method: PaymentMethod::Cash,
                card_last_four: None,
                paid_at: None,
            },
        )
        .acting_as(&me)
        .await;
    app.halogen()
        .update_raw::<BookingGuestResource>(their_guest.id, json!({"name": "Mine now"}))
        .acting_as(&me)
        .await;

    let theirs = Booking::find_or_fail(theirs.id).await?;
    assert_ne!(theirs.contact_name, "Tan Mei Ling");
    assert!(theirs.deleted_at.is_none());
    assert_eq!(Payment::query().count().await?, 0);
    assert_ne!(BookingGuest::find_or_fail(their_guest.id).await?.name, "Mine now");

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn staff_and_up_see_every_booking_the_deleted_ones_too(app: Application) -> laravel::Result<()> {
    let customer = user(Role::Customer).await?;
    let (a, b) = (booking_for(Some(&customer)).await?, booking_for(None).await?);
    let trashed = Booking::factory().deleted().create().await?;

    for role in [Role::SuperAdmin, Role::Manager, Role::Staff] {
        let who = user(role).await?;
        let page = app
            .halogen()
            .index::<BookingResource>()
            .acting_as(&who)
            .await
            .assert_halogen();
        assert_eq!(listed(&page.page().props), [a.id, b.id], "{role:?}");
        let page = app
            .halogen()
            .filter_named("trashed", "1")
            .index::<BookingResource>()
            .acting_as(&who)
            .await
            .assert_halogen();
        assert!(
            listed(&page.page().props).contains(&trashed.id),
            "{role:?} sees the trash"
        );
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_buttons_of_a_booking_follow_its_state_and_the_role(app: Application) -> laravel::Result<()> {
    let manager = user(Role::Manager).await?;
    let booking = booking_for(None).await?;

    let offered = |response: laravel::testing::TestResponse| {
        let page = response.assert_halogen();
        serde_json::to_string(&page.page().props["actionStates"]).unwrap()
    };
    let before = offered(
        app.halogen()
            .show::<BookingResource>(booking.id)
            .acting_as(&manager)
            .await,
    );
    assert!(
        before.contains("record-full") && before.contains("record-deposit"),
        "{before}"
    );
    assert!(
        !before.contains("record-balance") && !before.contains("delete-latest-payment"),
        "{before}"
    );

    paid(&booking, PaymentKind::Deposit, 40_000).await?;
    let after = offered(
        app.halogen()
            .show::<BookingResource>(booking.id)
            .acting_as(&manager)
            .await,
    );
    assert!(
        after.contains("record-balance") && after.contains("delete-latest-payment"),
        "{after}"
    );
    assert!(
        !after.contains("record-full") && !after.contains("record-deposit"),
        "{after}"
    );
    assert!(
        after.contains("/bookings/") && after.contains("invoice.pdf") && after.contains("receipt.pdf"),
        "{after}"
    );

    let staff = user(Role::Staff).await?;
    let staff_sees = offered(
        app.halogen()
            .show::<BookingResource>(booking.id)
            .acting_as(&staff)
            .await,
    );
    assert!(
        staff_sees.contains("record-balance") && !staff_sees.contains("delete-latest-payment"),
        "{staff_sees}"
    );

    let _ = RecordBalance;

    Ok(())
}
