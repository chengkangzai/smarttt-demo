use laravel::db::Transaction;

/// The categories a tour may be filed under, and what a new tour starts with. The next migration fills them.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("settings", |table| {
            table.json("tour_categories").default("[]");
            table.integer("default_tour_days").unsigned().default(3);
            table.integer("default_tour_nights").unsigned().default(4);
            table.boolean("default_tour_active").default(true);
        })
        .await
}
