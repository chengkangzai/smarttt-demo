use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("feedback", |table| {
            table.id();
            table.string("name").nullable();
            table.text("content");
            table.json("images");
            table.boolean("is_listed").default(false);
            table.timestamps();
            table.soft_deletes();

            table.index(["is_listed", "deleted_at", "created_at"]);
        })
        .await
}
