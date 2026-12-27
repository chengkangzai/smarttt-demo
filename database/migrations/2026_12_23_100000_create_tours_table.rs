use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tours", |table| {
            table.id();
            table.string("tour_code");
            table.string("name");
            table.string("slug").unique();
            table.string("category").index();
            table.integer("days").unsigned();
            table.integer("nights").unsigned();
            table.boolean("is_active").default(true);
            table.string("thumbnail_path").nullable();
            table.string("itinerary_path").nullable();
            table.json("countries");
            table.timestamps();
            table.soft_deletes();

            table.index(["is_active", "deleted_at"]);
        })
        .await
}
