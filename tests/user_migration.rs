use laravel::db;
use laravel::testing::prelude::*;

const MIGRATION: &str = "2026_12_24_110001_make_admins_super_admins";

/// Makes `migrate` run the migration again. The columns come from the migration before it, which has run.
async fn before_the_migration() -> laravel::Result<()> {
    db::query!("DELETE FROM migrations WHERE migration = {MIGRATION}")
        .delete()
        .await?;

    Ok(())
}

async fn user(email: &str, is_admin: bool) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO users (name, email, password, is_admin, created_at, updated_at)
         VALUES ({email}, {email}, 'x', {is_admin}, NOW(), NOW())"
    )
    .insert()
    .await?;

    Ok(())
}

async fn role_of(email: &str) -> laravel::Result<Option<String>> {
    Ok(db::query!("SELECT role FROM users WHERE email = {email}")
        .scalar::<Option<String>>()
        .await?
        .flatten())
}

#[laravel::test]
async fn an_admin_becomes_a_super_admin_and_anyone_else_has_no_role(app: Application) -> laravel::Result<()> {
    before_the_migration().await?;
    user("admin@example.com", true).await?;
    user("visitor@example.com", false).await?;

    app.command("migrate").await.assert_successful();

    assert_eq!(role_of("admin@example.com").await?.as_deref(), Some("super_admin"));
    assert_eq!(role_of("visitor@example.com").await?, None);

    let deleted = db::query!("SELECT COUNT(*) FROM users WHERE deleted_at IS NOT NULL")
        .scalar::<i64>()
        .await?;
    assert_eq!(deleted, Some(0));
    Ok(())
}

#[laravel::test]
async fn the_is_admin_column_stays_for_the_version_that_still_reads_it(app: Application) -> laravel::Result<()> {
    before_the_migration().await?;
    user("admin@example.com", true).await?;

    app.command("migrate").await.assert_successful();

    let is_admin = db::query!("SELECT is_admin FROM users WHERE email = 'admin@example.com'")
        .scalar::<bool>()
        .await?;
    assert_eq!(is_admin, Some(true));
    Ok(())
}
