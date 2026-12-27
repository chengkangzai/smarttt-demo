use laravel::db::Transaction;

/// One row for each time the demo's sample content was put back. Without a row, `demo:reset` refuses to clear a
/// database that holds content, and with one, the site knows when the next reset is due.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("demo_resets", |table| {
            table.id();
            table.timestamp("reset_at");
        })
        .await
}
