//! `DEMO_MODE` is off by default and pinned off in tests.

use app::config::Features;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_switch_is_off_in_tests(_app: Application) {
    assert!(!Features::demo());
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_test_turns_the_switch_on_by_asking_for_that_application(_app: Application) {
    assert!(Features::demo());
}
