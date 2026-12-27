//! The activity log's table exists on both sites, and starts empty. Ashween never writes to it.

use laravel::db;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_table_exists_and_is_empty_on_ashween(_app: Application) -> laravel::Result<()> {
    assert_eq!(db::table("activity_log").count().await?, 0);

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_table_exists_and_is_empty_on_the_agency_site(_app: Application) -> laravel::Result<()> {
    assert_eq!(db::table("activity_log").count().await?, 0);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_table_exists_and_is_empty_on_the_demo(_app: Application) -> laravel::Result<()> {
    assert_eq!(db::table("activity_log").count().await?, 0);

    Ok(())
}
