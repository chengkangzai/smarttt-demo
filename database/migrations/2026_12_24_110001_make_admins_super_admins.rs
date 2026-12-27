use laravel::db::Transaction;

/// An admin becomes a super admin, and anyone else has no role. It is a migration of its own, since MySQL commits
/// the one before it.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("UPDATE users SET role = 'super_admin' WHERE is_admin = TRUE")
        .statement()
        .await?;

    Ok(())
}
