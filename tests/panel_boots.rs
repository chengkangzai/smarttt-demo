//! The panel's resources and pages fit together, as its boot checks with the application's
//! configuration: their slugs, their labels, the resources of their relationships' models, what each
//! resource's builders found wrong, the components that the asset modules list, and the plugins'
//! config sections.

use laravel::testing::prelude::*;

#[laravel::test]
fn panel_boots(_app: Application) {
    halogen::testing::assert_panel_boots(&app::admin::panel());
}

/// Laravel Cloud makes an app's only bucket its default disk, and ours is public.
fn app_whose_default_disk_is_the_public_bucket() -> Application {
    app::testing::configure()
        .with_env(
            "LARAVEL_CLOUD_DISK_CONFIG",
            r#"[{"disk":"public","bucket":"ashween","endpoint":"https://objects.example.com","access_key_id":"id","access_key_secret":"secret","url":"https://ashween-public.laravel.cloud","is_default":true}]"#,
        )
        .with_env("FILESYSTEM_DISK", "public")
        .create()
}

#[laravel::test(app = app_whose_default_disk_is_the_public_bucket)]
async fn the_panel_opens_when_the_default_disk_is_public(app: Application) {
    app.get("/admin/login").await.assert_ok();
}
