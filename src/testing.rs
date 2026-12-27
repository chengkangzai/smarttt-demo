use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// Create a fresh application for tests, reading `.env.testing` or `.env` with the overrides below.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    without_refresh().refresh_database()
}

/// The test application before it picks a database: for a test that needs real connections, since a refreshed
/// database runs every connection of a test in one transaction that never commits.
pub fn without_refresh() -> ApplicationBuilder {
    crate::configure().for_testing(env!("CARGO_MANIFEST_DIR")).with_envs([
        ("AGENCY_FEATURES", "false"),
        ("DEMO_MODE", "false"),
        ("APP_ENV", "testing"),
        ("APP_DEBUG", "true"),
        ("APP_URL", "http://localhost"),
        ("BCRYPT_ROUNDS", "4"),
        ("BROADCAST_CONNECTION", "discard"),
        ("CACHE_STORE", "memory"),
        ("FEATURE_STORE", "memory"),
        ("INERTIA_SSR", "false"),
        ("MAIL_MAILER", "log"),
        ("OTEL_SDK_DISABLED", "true"),
        ("QUEUE_CONNECTION", "sync"),
        ("SEARCH_ENGINE", "database"),
        ("SESSION_DRIVER", "memory"),
        ("SMS_SENDER", "log"),
        ("WORKFLOW_STORE", "memory"),
    ])
}

/// An application with the users and roles switched on, for `#[laravel::test(app = app::testing::with_agency_features)]`.
pub fn with_agency_features() -> Application {
    configure().with_env("AGENCY_FEATURES", "true").create()
}

/// An application with the demo switched on, and the users and roles it needs.
pub fn with_demo_mode() -> Application {
    configure()
        .with_env("AGENCY_FEATURES", "true")
        .with_env("DEMO_MODE", "true")
        .create()
}
