//! The booking form: a booking is made from choices, and what the browser says about money, the customer or who made
//! it is never believed.

use app::admin::resources::BookingResource;
use app::models::{Booking, BookingGuest, Package, PackagePrice, Role, User};
use halogen::testing::prelude::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};

async fn staff() -> laravel::Result<User> {
    User::factory().role(Role::Staff).create().await
}

async fn customer() -> laravel::Result<User> {
    User::factory().role(Role::Customer).create().await
}

/// An open departure with one price of RM 2,180 and 5 seats.
async fn departure() -> laravel::Result<(Package, PackagePrice)> {
    let package = Package::factory().create().await?;
    let price =
        create!(PackagePrice::factory() { package: &package, name: "Adult twin share", price_sen: 218_000, seats: 5 })
            .await?;

    Ok((package, price))
}

/// The form as the browser sends it.
fn form(package: &Package, guests: Value) -> Value {
    json!({
        "package_id": package.id,
        "contact_name": "Lim Wei Jie",
        "contact_phone": "+60 12-555 0101",
        "notes": "Window seats, please.",
        "guests": guests,
    })
}

fn guest(price: &PackagePrice) -> Value {
    json!({"name": "Lim Wei Jie", "package_price_id": price.id})
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn staff_make_a_booking_and_the_guests_take_the_price_from_the_database(app: Application) -> laravel::Result<()> {
    let staff = staff().await?;
    let (package, price) = departure().await?;

    app.halogen()
        .store_raw::<BookingResource>(form(&package, json!([guest(&price), guest(&price)])))
        .acting_as(&staff)
        .await
        .assert_redirect_contains("/admin/bookings/");

    let booking = Booking::query()
        .with(Booking::guests)
        .first()
        .await?
        .expect("a booking");
    assert_eq!(booking.package_id, package.id);
    assert_eq!(booking.made_by_id, staff.id);
    assert_eq!(booking.contact_name, "Lim Wei Jie");
    assert_eq!(booking.total().sen(), 436_000);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn amounts_the_browser_adds_are_ignored(app: Application) -> laravel::Result<()> {
    let customer = customer().await?;
    let (package, price) = departure().await?;
    let mut body = form(
        &package,
        json!([{"name": "Lim", "package_price_id": price.id, "price_sen": 1, "price": "RM 0.01", "amount_sen": 1}]),
    );
    body["price_sen"] = json!(1);
    body["total_sen"] = json!(1);
    body["amount_sen"] = json!(1);
    body["deposit_sen"] = json!(1);

    app.halogen()
        .store_raw::<BookingResource>(body)
        .acting_as(&customer)
        .await
        .assert_redirect_contains("/admin/bookings/");

    let guests = BookingGuest::query().get().await?;
    assert_eq!(
        guests.iter().map(|guest| guest.price_sen).collect::<Vec<_>>(),
        [218_000]
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_customer_cannot_book_for_another_user_or_as_another_maker(app: Application) -> laravel::Result<()> {
    let (me, someone) = (customer().await?, customer().await?);
    let (package, price) = departure().await?;
    let mut body = form(&package, json!([guest(&price)]));
    body["customer_id"] = json!(someone.id);
    body["made_by_id"] = json!(someone.id);

    app.halogen()
        .store_raw::<BookingResource>(body)
        .acting_as(&me)
        .await
        .assert_redirect_contains("/admin/bookings/");

    let booking = Booking::query().first().await?.expect("a booking");
    assert_eq!((booking.customer_id, booking.made_by_id), (Some(me.id), me.id));

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn staff_may_pick_a_customer_and_not_a_made_by(app: Application) -> laravel::Result<()> {
    let (staff, other_staff, picked) = (staff().await?, staff().await?, customer().await?);
    let (package, price) = departure().await?;
    let mut body = form(&package, json!([guest(&price)]));
    body["customer_id"] = json!(picked.id);
    body["made_by_id"] = json!(other_staff.id);

    app.halogen()
        .store_raw::<BookingResource>(body)
        .acting_as(&staff)
        .await
        .assert_redirect_contains("/admin/bookings/");

    let booking = Booking::query().first().await?.expect("a booking");
    assert_eq!((booking.customer_id, booking.made_by_id), (Some(picked.id), staff.id));

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn what_cannot_be_booked_is_refused_with_a_message_and_nothing_is_written(
    app: Application,
) -> laravel::Result<()> {
    let staff = staff().await?;
    let (package, price) = departure().await?;
    let (other_package, other_price) = departure().await?;
    let inactive = create!(PackagePrice::factory().inactive() { package: &package }).await?;
    let deleted = create!(PackagePrice::factory().deleted() { package: &package }).await?;
    let closed = Package::factory().inactive().create().await?;
    let closed_price = create!(PackagePrice::factory() { package: &closed }).await?;
    let past = create!(Package::factory() { departs_on: laravel::time::today().saturating_sub(1.days()) }).await?;
    let past_price = create!(PackagePrice::factory() { package: &past }).await?;
    let gone = Package::factory().deleted().create().await?;
    let gone_price = create!(PackagePrice::factory() { package: &gone }).await?;
    let _ = other_package;

    for (why, body) in [
        ("zero guests", form(&package, json!([]))),
        ("no guests key", form(&package, Value::Null)),
        (
            "the price of another package",
            form(&package, json!([guest(&other_price)])),
        ),
        ("an inactive price", form(&package, json!([guest(&inactive)]))),
        ("a deleted price", form(&package, json!([guest(&deleted)]))),
        (
            "a package that is not active",
            form(&closed, json!([guest(&closed_price)])),
        ),
        ("a package that has left", form(&past, json!([guest(&past_price)]))),
        ("a package in the trash", form(&gone, json!([guest(&gone_price)]))),
        (
            "no such price",
            form(&package, json!([{"name": "Lim", "package_price_id": 999_999}])),
        ),
        (
            "six guests for five seats",
            form(&package, Value::Array(vec![guest(&price); 6])),
        ),
        (
            "a guest without a name",
            form(&package, json!([{"name": "", "package_price_id": price.id}])),
        ),
        ("a phone that is not one", {
            let mut body = form(&package, json!([guest(&price)]));
            body["contact_phone"] = json!("call me");
            body
        }),
        ("a card number in the notes", {
            let mut body = form(&package, json!([guest(&price)]));
            body["notes"] = json!("card 4242 4242 4242 4242");
            body
        }),
    ] {
        let response = app.halogen().store_raw::<BookingResource>(body).acting_as(&staff).await;
        assert!(
            matches!(response.status().as_u16(), 302 | 303 | 422),
            "{why}: {}",
            response.status()
        );
        assert!(!response.text().contains("4242"), "{why}: the number came back");
        assert_eq!(Booking::query().count().await?, 0, "{why} made a booking");
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_booking_that_is_refused_says_why_beside_the_field(app: Application) -> laravel::Result<()> {
    let staff = staff().await?;
    let (package, price) = departure().await?;

    let response = app
        .halogen()
        .store_raw::<BookingResource>(form(&package, Value::Array(vec![guest(&price); 6])))
        .acting_as(&staff)
        .await;
    let page = app
        .get("/admin/bookings/create")
        .with_cookies_from(&response)
        .acting_as(&staff)
        .await
        .text();

    assert!(
        page.contains("seats") || response.text().contains("seats"),
        "{}",
        response.text()
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_create_form_is_prefilled_from_a_link_and_a_customer_does_not_see_the_customer_field(
    app: Application,
) -> laravel::Result<()> {
    let customer = customer().await?;
    let staff = staff().await?;
    let (package, _) = departure().await?;
    let link = format!("/admin/bookings/create?fill[package_id]={}", package.id);

    let page = app.get(&link).acting_as(&customer).await;
    let page = page.assert_halogen();
    let text = serde_json::to_string(&page.page().props).unwrap();
    assert!(
        text.contains("\"optionLabels\":{\"package_id\":\""),
        "the departure of the link is chosen: {text}"
    );
    assert!(
        !text.contains("\"customer_id\""),
        "a customer is not asked who the customer is"
    );

    let page = app.get(&link).acting_as(&staff).await;
    let text = serde_json::to_string(&page.assert_halogen().page().props).unwrap();
    assert!(text.contains("\"customer_id\""));
    assert!(
        !text.contains("\"default\":true"),
        "the demo notice is for the demo alone: {text}"
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn in_the_demo_the_form_says_to_use_made_up_names(app: Application) -> laravel::Result<()> {
    let customer = customer().await?;

    let page = app.get("/admin/bookings/create").acting_as(&customer).await;
    let text = serde_json::to_string(&page.assert_halogen().page().props).unwrap();

    assert!(text.contains("made-up names"), "{text}");
    assert!(
        text.contains("\"name\":\"demo\"") && text.contains("\"default\":true"),
        "the demo flag is on: {text}"
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn only_the_contact_and_the_notes_are_edited_and_the_guests_stay_as_booked(
    app: Application,
) -> laravel::Result<()> {
    let staff = staff().await?;
    let (package, price) = departure().await?;
    let (other_package, other_price) = departure().await?;
    let booking = Booking::make(
        &staff,
        app::models::NewBooking {
            package_id: package.id,
            customer_id: None,
            contact_name: "Lim Wei Jie".into(),
            contact_phone: "+60 12-555 0101".into(),
            notes: None,
            guests: vec![app::models::NewGuest {
                package_price_id: price.id,
                name: "Lim".into(),
            }],
        },
    )
    .await?;

    app.halogen()
        .update_raw::<BookingResource>(
            booking.id,
            json!({
                "package_id": other_package.id,
                "customer_id": staff.id,
                "contact_name": "Tan Mei Ling",
                "contact_phone": "+60 3-5550 0100",
                "notes": "Vegetarian meals.",
                "guests": [{"name": "X", "package_price_id": other_price.id}],
                "price_sen": 1,
            }),
        )
        .acting_as(&staff)
        .await;

    let booking = Booking::query().with(Booking::guests).find_or_fail(booking.id).await?;
    assert_eq!(
        (
            booking.contact_name.as_str(),
            booking.contact_phone.as_str(),
            booking.notes.as_deref()
        ),
        ("Tan Mei Ling", "+60 3-5550 0100", Some("Vegetarian meals."))
    );
    assert_eq!((booking.package_id, booking.customer_id), (package.id, None));
    assert_eq!(booking.guests.len(), 1);
    assert_eq!(
        (booking.guests[0].package_price_id, booking.guests[0].price_sen),
        (price.id, 218_000)
    );

    Ok(())
}

/// What a search of the options of a field of the form answers.
async fn options(app: &Application, user: &User, field: &str) -> (u16, String) {
    let response = app
        .get(format!("/admin/bookings/fields/{field}/options?search="))
        .acting_as(user)
        .await;

    (response.status().as_u16(), response.text())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_price_is_offered_by_its_name_first_with_the_seats_left(app: Application) -> laravel::Result<()> {
    let (package, _) = departure().await?;
    let tour = package.tour().first_or_fail().await?.name;
    let day = package.departs_on.strftime("%-d %b %Y");

    let (_, offered) = options(&app, &staff().await?, "guests.package_price_id").await;
    assert!(
        offered.contains(&format!("Adult twin share RM 2,180 (5 left), {day}, {tour}")),
        "{offered}"
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn only_whoever_picks_the_customer_may_search_the_customers(app: Application) -> laravel::Result<()> {
    let (asking, other) = (customer().await?, customer().await?);

    let (status, seen_by_staff) = options(&app, &staff().await?, "customer_id").await;
    assert!(
        status == 200 && seen_by_staff.contains(&other.email),
        "{status} {seen_by_staff}"
    );

    let (status, seen_by_a_customer) = options(&app, &asking, "customer_id").await;
    assert!(
        status >= 400 && !seen_by_a_customer.contains(&other.email),
        "{status} {seen_by_a_customer}"
    );

    Ok(())
}
