use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("highlights", |table| {
            table.id();
            table.foreign_id("tour_id").constrained().cascade_on_delete();
            table.string("place");
            table.text("description");
            table.integer("order").unsigned();
            table.timestamps();
            table.soft_deletes();

            table.index(["tour_id", "deleted_at", "order"]);
        })
        .await
}
