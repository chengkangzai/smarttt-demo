//! The activity log's table exists, and starts empty.

use laravel::db;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_table_exists_and_is_empty(_app: Application) -> laravel::Result<()> {
    assert_eq!(db::table("activity_log").count().await?, 0);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_table_exists_and_is_empty_on_the_demo(_app: Application) -> laravel::Result<()> {
    assert_eq!(db::table("activity_log").count().await?, 0);

    Ok(())
}
