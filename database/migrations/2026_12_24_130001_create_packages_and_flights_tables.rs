use laravel::db::Transaction;

/// A package is one departure of a tour. Flights are shared: a flight serves any number of packages, in the order
/// `flight_package.position` gives. The database keeps a tour that has a package and a flight that a package uses.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("packages", |table| {
            table.id();
            table.foreign_id("tour_id").constrained().restrict_on_delete();
            table.date("departs_on");
            table.boolean("is_active").default(true);
            table.timestamps();
            table.soft_deletes();

            table.index(["departs_on", "is_active", "deleted_at"]);
        })
        .await?;

    tx.schema()
        .create("package_prices", |table| {
            table.id();
            table.foreign_id("package_id").constrained().cascade_on_delete();
            table.string("name");
            table.integer("price_sen").unsigned();
            table.integer("seats").unsigned();
            table.boolean("is_active").default(true);
            table.timestamps();
            table.soft_deletes();
        })
        .await?;

    tx.schema()
        .create("flights", |table| {
            table.id();
            table.foreign_id("airline_id").constrained().restrict_on_delete();
            table.string("number");
            table
                .foreign_id("departure_airport_id")
                .references("airports")
                .restrict_on_delete();
            table
                .foreign_id("arrival_airport_id")
                .references("airports")
                .restrict_on_delete();
            // The local times printed on a ticket, each in its own airport's time zone.
            table.date_time("departs_at");
            table.date_time("arrives_at");
            table.string("class");
            table.string("type");
            table.integer("price_sen").unsigned().default(0);
            table.timestamps();
            table.soft_deletes();

            table.index("departs_at");
        })
        .await?;

    tx.schema()
        .create("flight_package", |table| {
            table.id();
            table.foreign_id("package_id").constrained().cascade_on_delete();
            table.foreign_id("flight_id").constrained().restrict_on_delete();
            table.integer("position").unsigned();
        })
        .await
}
