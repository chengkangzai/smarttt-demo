use laravel::db::Transaction;

/// The panel lists feedback newest first, which sorts by this column.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("feedback", |table| {
            table.index(["created_at"]);
        })
        .await
}
