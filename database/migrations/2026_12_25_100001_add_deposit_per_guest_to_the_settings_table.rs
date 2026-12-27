use laravel::db::Transaction;

/// What a deposit costs for each guest, in sen: RM 200 until the agency says otherwise.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("settings", |table| {
            table.integer("deposit_per_guest_sen").unsigned().default(20_000);
        })
        .await
}
