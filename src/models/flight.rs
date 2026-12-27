use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::Enum;
use laravel::time::{Timestamp, civil};
use serde::{Deserialize, Serialize};

use crate::models::{Action, Area, User, screen_of};

/// An airline from the short fixed list that a migration loads. There is no screen to edit it.
#[model]
pub struct Airline {
    pub id: u64,
    pub name: String,
    pub iata: String,
}

/// An airport from the short fixed list that a migration loads. Its time zone is an IANA name.
#[model]
pub struct Airport {
    pub id: u64,
    pub name: String,
    pub city: String,
    pub country: String,
    pub iata: String,
    pub time_zone: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum, halogen::HasLabel, halogen::HasOptions)]
#[serde(rename_all = "snake_case")]
pub enum FlightClass {
    Economy,
    PremiumEconomy,
    Business,
    First,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum, halogen::HasLabel, halogen::HasOptions)]
#[serde(rename_all = "snake_case")]
pub enum FlightType {
    Outbound,
    Return,
    Domestic,
}

/// One leg a package uses. Both times are the local times printed on the ticket: `departs_at` in the departure
/// airport's time zone and `arrives_at` in the arrival airport's.
#[model]
pub struct Flight {
    pub id: u64,
    pub airline_id: u64,
    pub number: String,
    pub departure_airport_id: u64,
    pub arrival_airport_id: u64,
    pub departs_at: civil::DateTime,
    pub arrives_at: civil::DateTime,
    pub class: FlightClass,
    pub r#type: FlightType,
    #[default]
    pub price_sen: u32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    #[belongs_to]
    pub airline: BelongsTo<Airline>,
    #[belongs_to(foreign_key = "departure_airport_id")]
    pub departure_airport: BelongsTo<Airport>,
    #[belongs_to(foreign_key = "arrival_airport_id")]
    pub arrival_airport: BelongsTo<Airport>,
}

impl Flight {
    /// What a ticket reads: "MH 851, Kuala Lumpur 09:40 to Hanoi 12:05", each time at its own airport. The airports
    /// must be loaded.
    pub fn line(&self) -> String {
        laravel::lang::get!(
            ":number, :from :departs to :to :arrives",
            number = self.number.clone(),
            from = self.departure_airport.city.clone(),
            departs = self.departs_at.strftime("%H:%M").to_string(),
            to = self.arrival_airport.city.clone(),
            arrives = self.arrives_at.strftime("%H:%M").to_string(),
        )
    }

    /// The minutes between take-off and landing, each local time read in its own airport's time zone, so that a
    /// flight west that lands at an earlier clock time still counts the hours it really flew. Negative when the
    /// flight lands before it leaves.
    pub fn minutes_in_the_air(
        departs_at: civil::DateTime,
        from_zone: &str,
        arrives_at: civil::DateTime,
        to_zone: &str,
    ) -> Result<i64, laravel::time::Error> {
        let takes_off = departs_at.in_tz(from_zone)?.timestamp();
        let lands = arrives_at.in_tz(to_zone)?.timestamp();

        Ok(lands.duration_since(takes_off).as_secs().div_euclid(60))
    }

    /// Whether the flight lands after it takes off, as real moments.
    pub fn lands_after_takeoff(
        departs_at: civil::DateTime,
        from_zone: &str,
        arrives_at: civil::DateTime,
        to_zone: &str,
    ) -> Result<bool, laravel::time::Error> {
        Ok(Self::minutes_in_the_air(departs_at, from_zone, arrives_at, to_zone)? > 0)
    }
}

/// Who may do what with the flights comes from the permission table. Without `AGENCY_FEATURES` the screens do not
/// exist.
pub struct FlightPolicy;

#[policy]
impl FlightPolicy {
    /// The history of a record is read by those who read the log, whatever they may do with the record.
    pub fn view_activity(user: &User, _record: &Flight) -> bool {
        user.may(Area::Activity, Action::View)
    }

    pub fn view_any(user: &User) -> Access {
        screen_of(user, Area::Flights, Action::List, "flights")
    }

    pub fn view(user: &User, _flight: &Flight) -> Access {
        screen_of(user, Area::Flights, Action::View, "flights")
    }

    pub fn create(user: &User) -> Access {
        screen_of(user, Area::Flights, Action::Create, "flights")
    }

    pub fn update(user: &User, _flight: &Flight) -> Access {
        screen_of(user, Area::Flights, Action::Update, "flights")
    }

    pub fn delete(user: &User, _flight: &Flight) -> Access {
        screen_of(user, Area::Flights, Action::Delete, "flights")
    }

    pub fn restore(user: &User, _flight: &Flight) -> Access {
        screen_of(user, Area::Flights, Action::Restore, "flights")
    }

    pub fn force_delete(_user: &User, _flight: &Flight) -> Access {
        Access::deny("Flights stay in the trash so they can be restored.")
    }
}

#[factory(Airline)]
pub struct AirlineFactory;

impl AirlineFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Airline> {
        create!(Airline {
            name: fake.company(),
            iata: fake.unique().alphanumeric(3),
        })
    }
}

#[factory(Airport)]
pub struct AirportFactory;

impl AirportFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Airport> {
        create!(Airport {
            name: fake.company(),
            city: fake.city(),
            country: fake.country(),
            iata: fake.unique().alphanumeric(3),
            time_zone: "Asia/Kuala_Lumpur",
        })
    }
}

#[factory(Flight)]
pub struct FlightFactory;

impl FlightFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Flight> {
        create!(Flight {
            airline: Airline::factory(),
            number: format!("MH {}", fake.number(9000..=9999)),
            departure_airport: Airport::factory(),
            arrival_airport: Airport::factory(),
            departs_at: civil::date(2027, 3, 1).at(9, 0, 0, 0),
            arrives_at: civil::date(2027, 3, 1).at(11, 0, 0, 0),
            class: FlightClass::Economy,
            r#type: FlightType::Outbound,
        })
    }

    pub fn deleted(self) -> Self {
        self.state(|flight, _| flight.deleted_at(laravel::now()))
    }
}
