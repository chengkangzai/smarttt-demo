//! Who gets an invoice or a receipt. Whoever may view the booking does, with a PDF that is named and not cached by a
//! shared cache; anyone else gets the same 404 as for an id that does not exist, and so does a site without
//! `AGENCY_FEATURES`.

use app::models::{Booking, BookingGuest, Package, PackagePrice, Payment, Role, User};
use laravel::model::create;
use laravel::testing::prelude::*;

async fn user(role: Role) -> laravel::Result<User> {
    User::factory().role(role).create().await
}

struct Case {
    booking: Booking,
    payment: Payment,
}

/// A booking of `customer` with a payment.
async fn booking_of(customer: Option<&User>) -> laravel::Result<Case> {
    let package = Package::factory().create().await?;
    let price = create!(PackagePrice::factory() { package: &package, seats: 50 }).await?;
    let booking = match customer {
        Some(customer) => create!(Booking::factory() { package: &package, customer_id: customer.id }).await?,
        None => create!(Booking::factory() { package: &package }).await?,
    };
    create!(BookingGuest::factory() { booking: &booking, package_price: &price }).await?;
    let payment = create!(Payment::factory() { booking: &booking }).await?;

    Ok(Case { booking, payment })
}

fn invoice(case: &Case) -> String {
    format!("/bookings/{}/invoice.pdf", case.booking.id)
}

fn receipt(case: &Case) -> String {
    format!("/payments/{}/receipt.pdf", case.payment.id)
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_pdf_is_a_named_pdf_that_a_shared_cache_must_not_keep(app: Application) -> laravel::Result<()> {
    let manager = user(Role::Manager).await?;
    let case = booking_of(None).await?;

    for (address, name) in [
        (invoice(&case), case.booking.number()),
        (receipt(&case), case.payment.number()),
    ] {
        let response = app.get(&address).acting_as(&manager).await;

        response.assert_ok();
        response.assert_header("content-type", "application/pdf");
        let disposition = response.header("content-disposition").unwrap_or_default().to_string();
        assert!(
            disposition.contains(&format!("filename=\"{name}.pdf\"")),
            "{disposition}"
        );
        let cache = response.header("cache-control").unwrap_or_default().to_string();
        assert!(
            cache.contains("private") && cache.contains("no-store") && !cache.contains("public"),
            "{cache}"
        );
        assert!(response.bytes().starts_with(b"%PDF-"), "{address}");
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn every_role_that_may_view_the_booking_gets_both_documents(app: Application) -> laravel::Result<()> {
    for role in [Role::SuperAdmin, Role::Manager, Role::Staff] {
        let who = user(role).await?;
        let case = booking_of(None).await?;

        assert_eq!(
            app.get(invoice(&case)).acting_as(&who).await.status().as_u16(),
            200,
            "{role:?} invoice"
        );
        assert_eq!(
            app.get(receipt(&case)).acting_as(&who).await.status().as_u16(),
            200,
            "{role:?} receipt"
        );
    }

    let customer = user(Role::Customer).await?;
    let own = booking_of(Some(&customer)).await?;
    assert_eq!(app.get(invoice(&own)).acting_as(&customer).await.status().as_u16(), 200);
    assert_eq!(app.get(receipt(&own)).acting_as(&customer).await.status().as_u16(), 200);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn anyone_else_gets_the_same_404_as_for_an_id_that_is_not_there(app: Application) -> laravel::Result<()> {
    let (me, other) = (user(Role::Customer).await?, user(Role::Customer).await?);
    let theirs = booking_of(Some(&other)).await?;
    let nobodys = booking_of(None).await?;
    let mine_deleted = booking_of(Some(&me)).await?;
    laravel::db::table("bookings")
        .filter(laravel::db::col("id").eq(mine_deleted.booking.id))
        .update(laravel::db::values! { deleted_at: laravel::now().timestamp() })
        .await?;
    let deleted_payment = booking_of(Some(&me)).await?;
    laravel::db::table("payments")
        .filter(laravel::db::col("id").eq(deleted_payment.payment.id))
        .update(laravel::db::values! { deleted_at: laravel::now().timestamp() })
        .await?;
    let no_role = User::factory().create().await?;

    let missing = app.get("/bookings/999999/invoice.pdf").acting_as(&me).await;
    assert_eq!(missing.status().as_u16(), 404);
    let missing_text = missing.text();

    for (why, address) in [
        ("another customer's invoice", invoice(&theirs)),
        ("another customer's receipt", receipt(&theirs)),
        ("a booking of nobody", invoice(&nobodys)),
        ("a payment of nobody", receipt(&nobodys)),
        ("their own deleted booking", invoice(&mine_deleted)),
        ("the receipt of their own deleted booking", receipt(&mine_deleted)),
        ("their own deleted payment", receipt(&deleted_payment)),
        ("an id that is not a number", "/bookings/abc/invoice.pdf".to_string()),
        (
            "a receipt id that is not there",
            "/payments/999999/receipt.pdf".to_string(),
        ),
    ] {
        let response = app.get(&address).acting_as(&me).await;
        assert_eq!(response.status().as_u16(), 404, "{why}");
        assert!(!response.bytes().starts_with(b"%PDF"), "{why}");
    }
    assert!(missing_text.len() < 5_000, "a plain page");

    for address in [invoice(&theirs), receipt(&theirs)] {
        assert_eq!(
            app.get(&address).await.status().as_u16(),
            404,
            "a guest is not sent to a login page: {address}"
        );
        assert_eq!(
            app.get(&address).acting_as(&no_role).await.status().as_u16(),
            404,
            "a user without a role"
        );
    }

    // A manager reads what a customer may not: a deleted booking, but never a deleted payment's receipt.
    let manager = user(Role::Manager).await?;
    assert_eq!(
        app.get(invoice(&mine_deleted))
            .acting_as(&manager)
            .await
            .status()
            .as_u16(),
        200
    );
    assert_eq!(
        app.get(receipt(&deleted_payment))
            .acting_as(&manager)
            .await
            .status()
            .as_u16(),
        404
    );

    Ok(())
}

#[laravel::test]
async fn without_the_switch_both_addresses_are_not_found_for_everyone(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let case = booking_of(None).await?;

    for address in [invoice(&case), receipt(&case)] {
        assert_eq!(
            app.get(&address).acting_as(&admin).await.status().as_u16(),
            404,
            "{address}"
        );
        assert_eq!(app.get(&address).await.status().as_u16(), 404, "{address}");
    }

    Ok(())
}
