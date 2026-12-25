use halogen::Icon;
use halogen::action::{
    ActionGroup, Actions, BulkActions, DeleteAction, DeleteBulkAction, EditAction, RestoreAction, RestoreBulkAction,
    ViewAction,
};
use halogen::entries::{Infolist, TextEntry};
use halogen::form::{DateTimePicker, Form, Select, TextInput};
use halogen::table::{DateFilter, SelectFilter, SortDirection, Table, TextColumn, TrashedFilter};
use laravel::time::civil;
use laravel::validation::{Field, Rule, RuleError, ValidationRule};

use crate::models::User;
use crate::models::money::input as money;
use crate::models::{Airline, Airport, Flight, FlightClass, FlightPolicy, PackageFlight};

/// The airlines whose name or code holds `search`. The lists have no screens of their own, so the form finds them.
async fn airlines_matching(search: String) -> laravel::Result<Vec<(u64, String)>> {
    let airlines = Airline::query()
        .filter(Airline::name.contains(search.as_str()) | Airline::iata.contains(search.as_str()))
        .order_by(Airline::name)
        .limit(50)
        .get()
        .await?;

    Ok(airlines
        .into_iter()
        .map(|airline| (airline.id, format!("{} ({})", airline.name, airline.iata)))
        .collect())
}

async fn airline_label(id: u64) -> laravel::Result<Option<String>> {
    Ok(Airline::find(id)
        .await?
        .map(|airline| format!("{} ({})", airline.name, airline.iata)))
}

/// The airports whose city, name or code holds `search`.
async fn airports_matching(search: String) -> laravel::Result<Vec<(u64, String)>> {
    let airports = Airport::query()
        .filter(
            Airport::city.contains(search.as_str())
                | Airport::name.contains(search.as_str())
                | Airport::iata.contains(search.as_str()),
        )
        .order_by(Airport::city)
        .limit(50)
        .get()
        .await?;

    Ok(airports
        .into_iter()
        .map(|airport| (airport.id, format!("{}, {}", airport.city, airport.iata)))
        .collect())
}

async fn airport_label(id: u64) -> laravel::Result<Option<String>> {
    Ok(Airport::find(id)
        .await?
        .map(|airport| format!("{}, {}", airport.city, airport.iata)))
}

/// A flight lands after it takes off, as real moments: each local time is read in its own airport's time zone. The rule
/// sits on the landing and looks at the other fields of the form.
struct LandsAfterTakeoff;

impl LandsAfterTakeoff {
    fn airport(field: &Field<'_>, key: &str) -> Option<u64> {
        let value = field.input.get(key)?;
        value
            .as_number()
            .and_then(|number| number.as_u64())
            .or_else(|| value.as_str()?.parse().ok())
    }

    fn time(field: &Field<'_>, key: &str) -> Option<civil::DateTime> {
        field.input.get(key)?.as_str()?.parse().ok()
    }
}

impl ValidationRule for LandsAfterTakeoff {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let (Some(departs_at), Some(arrives_at)) = (Self::time(field, "departs_at"), Self::time(field, "arrives_at"))
        else {
            return Ok(());
        };
        let (Some(from), Some(to)) = (
            Self::airport(field, "departure_airport_id"),
            Self::airport(field, "arrival_airport_id"),
        ) else {
            return Ok(());
        };
        let (Some(from), Some(to)) = (Airport::find(from).await?, Airport::find(to).await?) else {
            return Ok(());
        };

        match Flight::lands_after_takeoff(departs_at, &from.time_zone, arrives_at, &to.time_zone) {
            Ok(true) => Ok(()),
            _ => Err(RuleError::invalid(format!(
                "The flight must land after it takes off. {} to {} is not a flight when each time is read at its own \
                 airport.",
                departs_at.strftime("%-d %b %H:%M"),
                arrives_at.strftime("%-d %b %H:%M")
            ))),
        }
    }
}

/// One leg that packages use, kept by the admins their role allows.
#[halogen::resource(
    model = Flight,
    policy = FlightPolicy,
    navigation_icon = Icon::Plane,
    record_title_attribute = Flight::number,
    soft_deletes = Flight::deleted_at
)]
impl halogen::ResourceHooks for FlightResource {
    /// A flight that a package uses stays, even when that package is in the trash, since it can come back. The screen
    /// still offers Delete, so that a click says to take the flight off the package first.
    async fn before_delete(flight: &Flight, _user: &User) -> laravel::Result<()> {
        if PackageFlight::query()
            .filter(PackageFlight::flight_id.eq(flight.id))
            .exists()
            .await?
        {
            return Err(laravel::abort_with(
                409,
                "A package uses this flight, so it can't be deleted. Take it off the package first.",
            ));
        }

        Ok(())
    }

    fn form(form: Form<Flight>) -> Form<Flight> {
        form.components((
            Select::new(Flight::airline_id)
                .label("Airline")
                .required()
                .search_results_with(airlines_matching)
                .option_label_with(airline_label),
            TextInput::new(Flight::number).required().max_length(20),
            Select::new(Flight::departure_airport_id)
                .label("From")
                .required()
                .search_results_with(airports_matching)
                .option_label_with(airport_label),
            Select::new(Flight::arrival_airport_id)
                .label("To")
                .required()
                .search_results_with(airports_matching)
                .option_label_with(airport_label),
            DateTimePicker::new(Flight::departs_at).required(),
            DateTimePicker::new(Flight::arrives_at)
                .required()
                .rule(Rule::custom(LandsAfterTakeoff)),
            Select::new(Flight::class)
                .enum_options()
                .required()
                .default(FlightClass::Economy),
            Select::new(Flight::r#type).enum_options().required(),
            TextInput::new(Flight::price_sen)
                .label("Price")
                .prefix("RM")
                .required()
                .format_state_with(money::to_ringgit)
                .dehydrate_state_with(money::to_sen)
                .rule(Rule::custom(money::IsAPrice)),
        ))
    }

    fn infolist(infolist: Infolist<Flight>) -> Infolist<Flight> {
        infolist.components((
            TextEntry::new(Flight::number),
            TextEntry::relationship(Flight::airline, Airline::name),
            TextEntry::relationship(Flight::departure_airport, Airport::name).label("From"),
            TextEntry::relationship(Flight::arrival_airport, Airport::name).label("To"),
            TextEntry::new(Flight::departs_at).label("Departs").date_time(),
            TextEntry::new(Flight::arrives_at).label("Arrives").date_time(),
        ))
    }

    fn table(table: Table<Flight>) -> Table<Flight> {
        table
            .columns((
                TextColumn::new(Flight::number).searchable(),
                TextColumn::relationship(Flight::departure_airport, Airport::iata).label("From"),
                TextColumn::relationship(Flight::arrival_airport, Airport::iata).label("To"),
                TextColumn::new(Flight::departs_at)
                    .label("Departs")
                    .date_time()
                    .sortable(),
                TextColumn::new(Flight::arrives_at).label("Arrives").date_time(),
                TextColumn::new(Flight::r#type).label("Type").badge(),
            ))
            .default_sort(Flight::departs_at, SortDirection::Asc)
            .filters((
                SelectFilter::new(Flight::airline_id)
                    .label("Airline")
                    .options_with(|_: User| airlines_matching(String::new())),
                SelectFilter::new(Flight::departure_airport_id)
                    .label("From")
                    .options_with(|_: User| airports_matching(String::new())),
                SelectFilter::new(Flight::arrival_airport_id)
                    .label("To")
                    .options_with(|_: User| airports_matching(String::new())),
                DateFilter::new(Flight::departs_at).label("Departs"),
                TrashedFilter::new().label("Deleted flights"),
            ))
    }

    fn record_actions(actions: Actions<Self>) -> Actions<Self> {
        actions.group(
            ActionGroup::new()
                .add::<ViewAction>()
                .add::<EditAction>()
                .add::<DeleteAction>()
                .add::<RestoreAction>(),
        )
    }

    fn toolbar_actions(actions: BulkActions<Self>) -> BulkActions<Self> {
        actions.add::<DeleteBulkAction>().add::<RestoreBulkAction>()
    }
}
