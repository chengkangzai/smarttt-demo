use laravel::testing::prelude::*;

#[laravel::test]
async fn the_doctor_finds_nothing_to_fix(app: Application) {
    app.command("halogen:doctor --strict").await.assert_successful();
}
