//! Making a booking: one place does it, in one transaction that locks the prices it counts. The amounts come from the
//! database and never from the caller, and what is not bookable is refused with a message.

use app::models::{Booking, BookingGuest, NewBooking, NewGuest, Package, PackagePrice, Role, Tour, User};
use laravel::model::create;
use laravel::task;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

/// An open departure with one price of `seats` seats at RM 2,180.
async fn departure(seats: u32) -> laravel::Result<(Package, PackagePrice)> {
    let package = Package::factory().create().await?;
    let price =
        create!(PackagePrice::factory() { package: &package, name: "Adult twin share", price_sen: 218_000, seats })
            .await?;

    Ok((package, price))
}

fn request(package: &Package, prices: &[&PackagePrice]) -> NewBooking {
    NewBooking {
        package_id: package.id,
        customer_id: None,
        contact_name: "Lim Wei Jie".into(),
        contact_phone: "+60 12-555 0101".into(),
        notes: None,
        guests: prices
            .iter()
            .enumerate()
            .map(|(number, price)| NewGuest {
                package_price_id: price.id,
                name: format!("Guest {}", number + 1),
            })
            .collect(),
    }
}

async fn staff() -> laravel::Result<User> {
    User::factory().role(Role::Staff).create().await
}

fn invalid_field(error: &laravel::Error) -> String {
    format!("{error:?}")
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_booking_copies_the_price_of_each_guest_from_the_database(_app: Application) -> laravel::Result<()> {
    let (package, price) = departure(5).await?;
    let staff = staff().await?;

    let booking = Booking::make(&staff, request(&package, &[&price, &price])).await?;
    assert_eq!(Booking::query().count().await?, 1);

    let guests = booking.guests().get().await?;
    assert_eq!(
        guests.iter().map(|guest| guest.price_sen).collect::<Vec<_>>(),
        [218_000, 218_000]
    );
    assert_eq!(booking.made_by_id, staff.id, "whoever makes it is made_by");

    // A later price change never alters the booking.
    let mut changed = PackagePrice::find_or_fail(price.id).await?;
    changed.update().price_sen(999_000_u32).await?;
    let booking = Booking::query().with(Booking::guests).find_or_fail(booking.id).await?;
    assert_eq!(booking.total().sen(), 436_000);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_last_seat_is_sold_once_when_two_people_book_at_the_same_moment(_app: Application) -> laravel::Result<()> {
    let (package, price) = departure(1).await?;
    let (one, other) = (staff().await?, staff().await?);
    let (first, second) = (request(&package, &[&price]), request(&package, &[&price]));

    let (a, b) = task::join!(Booking::make(&one, first), Booking::make(&other, second));

    assert_eq!(
        [a.is_ok(), b.is_ok()].iter().filter(|won| **won).count(),
        1,
        "{a:?} {b:?}"
    );
    assert_eq!(BookingGuest::query().count().await?, 1);
    assert_eq!(Booking::query().count().await?, 1);
    let lost = a.err().or(b.err()).expect("one booking is refused");
    assert!(invalid_field(&lost).contains("sold out"), "{lost:?}");
    assert_eq!(Booking::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn many_people_at_once_never_take_more_seats_than_a_price_has(_app: Application) -> laravel::Result<()> {
    let (package, price) = departure(3).await?;
    let people = [
        staff().await?,
        staff().await?,
        staff().await?,
        staff().await?,
        staff().await?,
        staff().await?,
    ];

    let results = task::map(people.iter().collect::<Vec<_>>(), 6, async |person| {
        Ok::<_, laravel::Error>(Booking::make(person, request(&package, &[&price])).await.is_ok())
    })
    .await?;

    assert_eq!(results.iter().filter(|won| **won).count(), 3);
    assert_eq!(BookingGuest::query().count().await?, 3);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_deleted_booking_gives_its_seats_back_and_restoring_asks_for_them_again(
    _app: Application,
) -> laravel::Result<()> {
    let (package, price) = departure(1).await?;
    let staff = staff().await?;

    let first = Booking::make(&staff, request(&package, &[&price])).await?;
    assert!(Booking::make(&staff, request(&package, &[&price])).await.is_err());

    Booking::remove(first.id).await?;
    let second = Booking::make(&staff, request(&package, &[&price])).await?;

    let refused = Booking::restore(first.id).await.expect_err("the seat is taken again");
    assert!(format!("{refused:?}").contains("taken"), "{refused:?}");
    assert!(Booking::find_or_fail(first.id).await?.deleted_at.is_some());

    Booking::remove(second.id).await?;
    Booking::restore(first.id).await?;
    assert!(Booking::find_or_fail(first.id).await?.deleted_at.is_none());

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn restoring_the_last_seat_twice_at_once_gives_it_to_one_booking(_app: Application) -> laravel::Result<()> {
    let (package, price) = departure(1).await?;
    let staff = staff().await?;
    let (first, second) = (Booking::make(&staff, request(&package, &[&price])).await?, {
        let other = create!(Booking::factory().deleted() { package: &package }).await?;
        create!(BookingGuest::factory() { booking: &other, package_price: &price, price_sen: 218_000 }).await?;
        other
    });
    Booking::remove(first.id).await?;

    let (a, b) = task::join!(Booking::restore(first.id), Booking::restore(second.id));

    assert_eq!([a.is_ok(), b.is_ok()].iter().filter(|won| **won).count(), 1);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn what_is_not_bookable_is_refused_and_nothing_is_written(_app: Application) -> laravel::Result<()> {
    let (package, price) = departure(5).await?;
    let (other_package, other_price) = departure(5).await?;
    let staff = staff().await?;
    let inactive = create!(PackagePrice::factory().inactive() { package: &package }).await?;
    let deleted = create!(PackagePrice::factory().deleted() { package: &package }).await?;
    let closed = create!(Package::factory().inactive() { tour: Tour::factory() }).await?;
    let closed_price = create!(PackagePrice::factory() { package: &closed, seats: 9 }).await?;
    let past = create!(Package::factory() { departs_on: laravel::time::today().saturating_sub(1.days()) }).await?;
    let past_price = create!(PackagePrice::factory() { package: &past, seats: 9 }).await?;

    let mut none = request(&package, &[&price]);
    none.guests.clear();
    let mut blank = request(&package, &[&price]);
    blank.guests[0].name = "  ".into();
    let mut many = request(&package, &[&price]);
    many.guests = (0..101)
        .map(|n| NewGuest {
            package_price_id: price.id,
            name: format!("Guest {n}"),
        })
        .collect();

    for (why, new) in [
        ("zero guests", none),
        ("a guest without a name", blank),
        ("more guests than a booking holds", many),
        ("the price of another package", request(&package, &[&other_price])),
        ("an inactive price", request(&package, &[&inactive])),
        ("a deleted price", request(&package, &[&deleted])),
        ("a package that is inactive", request(&closed, &[&closed_price])),
        ("a package that has left", request(&past, &[&past_price])),
        ("more guests than seats", request(&package, &[&price; 6])),
        (
            "no such package",
            NewBooking {
                package_id: 999_999,
                ..request(&package, &[&price])
            },
        ),
    ] {
        assert!(Booking::make(&staff, new).await.is_err(), "{why} was booked");
    }
    let _ = other_package;
    assert_eq!(Booking::query().count().await?, 0);
    assert_eq!(BookingGuest::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_customers_booking_is_always_their_own_and_staff_may_pick_a_customer(
    _app: Application,
) -> laravel::Result<()> {
    let (package, price) = departure(9).await?;
    let (customer, another) = (
        User::factory().role(Role::Customer).create().await?,
        User::factory().role(Role::Customer).create().await?,
    );
    let staff = staff().await?;
    let manager = User::factory().role(Role::Manager).create().await?;

    let mine = Booking::make(
        &customer,
        NewBooking {
            customer_id: Some(another.id),
            ..request(&package, &[&price])
        },
    )
    .await?;
    assert_eq!((mine.customer_id, mine.made_by_id), (Some(customer.id), customer.id));

    let picked = Booking::make(
        &staff,
        NewBooking {
            customer_id: Some(another.id),
            ..request(&package, &[&price])
        },
    )
    .await?;
    assert_eq!((picked.customer_id, picked.made_by_id), (Some(another.id), staff.id));

    let none = Booking::make(&manager, request(&package, &[&price])).await?;
    assert_eq!(none.customer_id, None);

    for not_a_customer in [
        staff.id,
        999_999,
        User::factory().role(Role::Customer).deleted().create().await?.id,
    ] {
        let refused = Booking::make(
            &staff,
            NewBooking {
                customer_id: Some(not_a_customer),
                ..request(&package, &[&price])
            },
        )
        .await;
        assert!(refused.is_err(), "{not_a_customer} was taken as a customer");
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_card_number_in_a_text_is_refused_without_repeating_it(_app: Application) -> laravel::Result<()> {
    let (package, price) = departure(9).await?;
    let staff = staff().await?;

    for number in ["4242 4242 4242 4242", "4242-4242-4242-4242", "4242424242424242"] {
        for edit in [0, 1, 2, 3] {
            let mut new = request(&package, &[&price]);
            match edit {
                0 => new.notes = Some(format!("paid with {number}")),
                1 => new.guests[0].name = number.to_string(),
                2 => new.contact_name = number.to_string(),
                _ => new.contact_phone = number.to_string(),
            }
            let error = Booking::make(&staff, new).await.expect_err("a card number was taken");
            assert!(
                !format!("{error:?}").contains("4242"),
                "the number was repeated: {error:?}"
            );
        }
    }
    assert_eq!(Booking::query().count().await?, 0);

    let mut fine = request(&package, &[&price]);
    fine.notes = Some("Flight 2027-03-01, room 1234".into());
    Booking::make(&staff, fine).await?;

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_booking_too_large_to_add_up_is_refused(_app: Application) -> laravel::Result<()> {
    let package = Package::factory().create().await?;
    let price = create!(PackagePrice::factory() { package: &package, price_sen: 100_000_000_u32, seats: 100 }).await?;
    let staff = staff().await?;

    let refused = Booking::make(&staff, request(&package, &[&price; 60])).await;

    assert!(refused.is_err());
    assert_eq!(Booking::query().count().await?, 0);

    Ok(())
}
