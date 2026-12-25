use laravel::db::Transaction;

/// A booking holds seats on one package. Each guest keeps the price they were given, in whole sen, so a later price
/// change never alters a booking. A payment is money already received; only the last four digits of a card are ever
/// kept, so the column can't hold more. The database keeps a package, a price or a booking that something refers to.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("bookings", |table| {
            table.id();
            table.foreign_id("package_id").constrained().restrict_on_delete();
            table
                .foreign_id("customer_id")
                .nullable()
                .references("users")
                .restrict_on_delete();
            table
                .foreign_id("made_by_id")
                .references("users")
                .restrict_on_delete();
            table.string("contact_name");
            table.string("contact_phone");
            table.text("notes").nullable();
            table.timestamps();
            table.soft_deletes();

            table.index(["package_id", "deleted_at"]);
            table.index("customer_id");
        })
        .await?;

    tx.schema()
        .create("booking_guests", |table| {
            table.id();
            table.foreign_id("booking_id").constrained().restrict_on_delete();
            table
                .foreign_id("package_price_id")
                .references("package_prices")
                .restrict_on_delete();
            table.string("name");
            table.integer("price_sen").unsigned();
            table.timestamps();

            table.index("package_price_id");
        })
        .await?;

    tx.schema()
        .create("payments", |table| {
            table.id();
            table.foreign_id("booking_id").constrained().restrict_on_delete();
            table
                .foreign_id("recorded_by_id")
                .references("users")
                .restrict_on_delete();
            table.string("kind");
            table.string("method");
            table.integer("amount_sen").unsigned();
            table.string("card_last_four").length(4).nullable();
            table.timestamp("paid_at");
            table.timestamps();
            table.soft_deletes();

            table.index(["paid_at", "deleted_at"]);
        })
        .await
}
