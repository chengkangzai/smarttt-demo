use laravel::db::Transaction;

/// A user has at most one role, and a deleted user stays in the table. `is_admin` stays too: the version that is
/// running while a deploy is under way still reads it. A later migration drops it.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("role").nullable().index();
            table.soft_deletes();
        })
        .await
}
