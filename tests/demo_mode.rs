//! `DEMO_MODE` sits beside `AGENCY_FEATURES`: off by default, pinned off in tests, and never without it.

use app::config::Features;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_switch_is_off_in_tests(_app: Application) {
    assert!(!Features::demo());
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_test_turns_both_switches_on_by_asking_for_that_application(_app: Application) {
    assert!(Features::demo());
    assert!(Features::agency());
}

#[tokio::test]
async fn the_application_refuses_to_start_with_demo_mode_and_no_agency_features() {
    let app = app::testing::configure().with_env("DEMO_MODE", "true").create();

    let error = format!("{:?}", app.boot().await.unwrap_err());

    assert!(error.contains("DEMO_MODE"), "{error}");
    assert!(error.contains("AGENCY_FEATURES"), "{error}");
}
