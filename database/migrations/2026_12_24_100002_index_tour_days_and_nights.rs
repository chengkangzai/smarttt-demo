use laravel::db::Transaction;

/// The tour list sorts by days and by nights.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tours", |table| {
            table.index(["days"]);
            table.index(["nights"]);
        })
        .await
}
