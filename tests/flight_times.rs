//! Flight times are the local wall times of a ticket. A flight lands after it takes off when that holds for the real
//! moments, each time read in its own airport's time zone.

use app::models::Flight;
use laravel::time::{ToSpan, civil};

const KUL: &str = "Asia/Kuala_Lumpur";
const CDG: &str = "Europe/Paris";
const CGK: &str = "Asia/Jakarta";

fn lasts(departs: civil::DateTime, from: &str, arrives: civil::DateTime, to: &str) -> i64 {
    Flight::minutes_in_the_air(departs, from, arrives, to).unwrap()
}

#[test]
fn a_night_flight_west_lands_the_next_morning_after_a_long_flight() {
    // 23:55 in Kuala Lumpur is 15:55 UTC. 06:30 in Paris in winter is 05:30 UTC the next morning.
    let departs = civil::date(2027, 1, 14).at(23, 55, 0, 0);
    let arrives = civil::date(2027, 1, 15).at(6, 30, 0, 0);

    assert_eq!(lasts(departs, KUL, arrives, CDG), 13 * 60 + 35);
}

#[test]
fn paris_in_summer_is_two_hours_behind_not_one() {
    // The same clock times in July: Paris is UTC+2, so the flight is an hour shorter.
    let departs = civil::date(2027, 7, 14).at(23, 55, 0, 0);
    let arrives = civil::date(2027, 7, 15).at(6, 30, 0, 0);

    assert_eq!(lasts(departs, KUL, arrives, CDG), 12 * 60 + 35);
}

#[test]
fn a_short_flight_west_may_land_at_the_clock_time_it_left() {
    // 10:00 in Kuala Lumpur is 02:00 UTC, and 10:00 in Jakarta is 03:00 UTC: an hour in the air.
    let clock = civil::date(2027, 3, 1).at(10, 0, 0, 0);

    assert_eq!(lasts(clock, KUL, clock, CGK), 60);
}

#[test]
fn a_flight_that_lands_before_it_leaves_is_refused() {
    let departs = civil::date(2027, 3, 1).at(10, 0, 0, 0);

    // 08:30 in Jakarta is 01:30 UTC, half an hour before the 02:00 UTC take-off.
    let before = civil::date(2027, 3, 1).at(8, 30, 0, 0);
    assert_eq!(lasts(departs, KUL, before, CGK), -30);
    assert!(!Flight::lands_after_takeoff(departs, KUL, before, CGK).unwrap());

    // Landing at the very moment of take-off is no flight either.
    let same_moment = civil::date(2027, 3, 1).at(9, 0, 0, 0);
    assert!(!Flight::lands_after_takeoff(departs, KUL, same_moment, CGK).unwrap());

    // An earlier clock time is fine when the zones make it later: Paris to Kuala Lumpur, east.
    let leaves_paris = civil::date(2027, 1, 20).at(22, 0, 0, 0);
    let lands_kul = civil::date(2027, 1, 21).at(16, 30, 0, 0);
    assert!(Flight::lands_after_takeoff(leaves_paris, CDG, lands_kul, KUL).unwrap());
}

#[test]
fn a_time_zone_the_clock_does_not_know_is_an_error_not_a_guess() {
    let clock = civil::date(2027, 3, 1).at(10, 0, 0, 0);

    assert!(Flight::minutes_in_the_air(clock, KUL, clock.checked_add(2.hours()).unwrap(), "Mars/Olympus").is_err());
}
