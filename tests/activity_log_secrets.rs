//! Never in the log: a password, its hash, a token, a card number or any part of one. Each test searches every column of
//! the whole table, and also checks that the log did write, so that an empty table is not mistaken for a clean one.

use app::admin::booking_actions::{PaymentInput, RecordDeposit};
use app::admin::resources::{BookingResource, UserResource};
use app::models::{ActivityEntry, Booking, BookingGuest, Package, PackagePrice, PaymentMethod, Role, User};
use halogen::testing::prelude::*;
use laravel::auth::ResetPasswordEmail;
use laravel::db::{self, values};
use laravel::mail;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

/// Every column of every row, as one text.
async fn everything_in_the_log() -> laravel::Result<(u64, String)> {
    let rows = ActivityEntry::query().get().await?;

    Ok((rows.len() as u64, serde_json::to_string(&rows)?))
}

async fn assert_none_of(secrets: &[&str], expecting_rows: bool) -> laravel::Result<()> {
    let (rows, text) = everything_in_the_log().await?;
    assert_eq!(rows > 0, expecting_rows, "the log held {rows} rows: {text}");
    for secret in secrets {
        assert!(!text.contains(secret), "{secret} is in the log: {text}");
    }

    Ok(())
}

async fn hash_of(user: &User) -> laravel::Result<String> {
    Ok(User::find_or_fail(user.id).await?.password.as_str().to_string())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_password_change_leaves_neither_password_nor_hash_nor_token(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    db::table("users")
        .filter(db::col("id").eq(manager.id))
        .update(values! { remember_token: "REMEMBER-TOKEN-0123456789" })
        .await?;

    app.put("/admin/password")
        .json(json!({
            "current_password": "password",
            "password": "a-better-passphrase-9",
            "password_confirmation": "a-better-passphrase-9",
        }))
        .acting_as(&manager)
        .await
        .assert_redirect();
    // Another save of the same user's record, as an admin editing them, writes an entry that could carry the columns.
    let admin = User::factory().role(Role::SuperAdmin).create().await?;
    app.halogen()
        .update_raw::<UserResource>(
            manager.id,
            json!({"name": "New Name", "email": manager.email, "role": "manager", "password": "another-passphrase-3"}),
        )
        .acting_as(&admin)
        .await
        .assert_redirect();

    let hash = hash_of(&manager).await?;
    assert_none_of(
        &[
            "a-better-passphrase-9",
            "another-passphrase-3",
            "REMEMBER-TOKEN-0123456789",
            &hash,
            "$2y$",
        ],
        true,
    )
    .await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_user_made_with_a_password_leaves_neither_password_nor_hash(app: Application) -> laravel::Result<()> {
    let admin = User::factory().role(Role::SuperAdmin).create().await?;

    app.halogen()
        .store_raw::<UserResource>(
            json!({"name": "Mei", "email": "mei@example.com", "role": "staff", "password": "a-long-password-77"}),
        )
        .acting_as(&admin)
        .await
        .assert_redirect();

    let mei = User::query()
        .filter(User::email.eq("mei@example.com"))
        .first()
        .await?
        .expect("Mei");
    let hash = hash_of(&mei).await?;
    assert_none_of(&["a-long-password-77", &hash, "$2y$"], true).await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_password_reset_leaves_neither_password_nor_hash_nor_link_token(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let mail = mail::fake();

    app.post("/admin/forgot-password")
        .json(json!({ "email": manager.email }))
        .await
        .assert_redirect();
    let emails = mail.queued::<ResetPasswordEmail>();
    let ResetPasswordEmail { token, .. } = emails[0].mailable();
    app.post("/admin/reset-password")
        .json(json!({
            "email": manager.email,
            "token": token,
            "password": "a-new-passphrase-7",
            "password_confirmation": "a-new-passphrase-7",
        }))
        .await
        .assert_redirect_to("/admin/login");

    let hash = hash_of(&manager).await?;
    assert_none_of(&["a-new-passphrase-7", token.as_str(), &hash, "$2y$"], true).await
}

async fn booking() -> laravel::Result<Booking> {
    let package = Package::factory().create().await?;
    let price = create!(PackagePrice::factory() { package: &package, price_sen: 100_000, seats: 50 }).await?;
    let booking = create!(Booking::factory() { package: &package }).await?;
    create!(BookingGuest::factory() { booking: &booking, package_price: &price, price_sen: 100_000_u32 }).await?;

    Ok(booking)
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_payment_with_the_last_four_digits_leaves_no_digits(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let booking = booking().await?;

    app.halogen()
        .call_action::<BookingResource, RecordDeposit>(
            booking.id,
            PaymentInput {
                method: PaymentMethod::Card,
                card_last_four: Some("7391".into()),
                paid_at: None,
            },
        )
        .acting_as(&manager)
        .await
        .assert_redirect();

    assert_none_of(&["7391"], true).await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_payment_refused_for_a_whole_card_number_leaves_no_part_of_it(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let booking = booking().await?;

    for number in ["5500005555555559", "5500 0055 5555 5559", "5500-0055-5555-5559"] {
        app.halogen()
            .call_action::<BookingResource, RecordDeposit>(
                booking.id,
                PaymentInput {
                    method: PaymentMethod::Card,
                    card_last_four: Some(number.into()),
                    paid_at: None,
                },
            )
            .acting_as(&manager)
            .await;
    }

    assert_none_of(&["5500", "0055", "5555", "5559"], false).await
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_booking_refused_for_a_card_number_in_a_name_leaves_no_part_of_it(app: Application) -> laravel::Result<()> {
    let staff = User::factory().role(Role::Staff).create().await?;
    let package = Package::factory().create().await?;
    let price = create!(PackagePrice::factory() { package: &package, price_sen: 100_000, seats: 5 }).await?;

    for number in ["5500005555555559", "5500 0055 5555 5559", "5500-0055-5555-5559"] {
        app.halogen()
            .store_raw::<BookingResource>(json!({
                "package_id": package.id,
                "contact_name": format!("Lim {number}"),
                "contact_phone": "+60 12-555 0101",
                "guests": [{"name": format!("Guest {number}"), "package_price_id": price.id}],
            }))
            .acting_as(&staff)
            .await
            .assert_unprocessable();
    }

    assert_eq!(Booking::query().count().await?, 0);
    assert_none_of(&["5500", "0055", "5555", "5559"], false).await
}
