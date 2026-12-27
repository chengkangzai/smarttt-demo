use app::config::Features;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_switch_is_off_in_tests(_app: Application) {
    assert!(!laravel::config().section::<Features>().agency);
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_test_turns_the_switch_on_by_asking_for_that_application(_app: Application) {
    assert!(laravel::config().section::<Features>().agency);
}
