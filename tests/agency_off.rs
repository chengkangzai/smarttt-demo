//! Without `AGENCY_FEATURES` the panel is what it was: a verified super admin opens it, and nobody else does.

use app::admin::dashboard::AdminDashboard;
use app::admin::resources::TourResource;
use app::models::{Role, User};
use halogen::testing::prelude::*;
use laravel::testing::prelude::*;

#[laravel::test]
async fn a_user_with_any_other_role_gets_a_403(app: Application) -> laravel::Result<()> {
    for role in [Role::Manager, Role::Staff, Role::Customer] {
        let user = User::factory().role(role).create().await?;

        app.halogen()
            .page::<AdminDashboard>()
            .acting_as(&user)
            .await
            .assert_forbidden();
        app.halogen()
            .index::<TourResource>()
            .acting_as(&user)
            .await
            .assert_forbidden();
    }
    Ok(())
}

#[laravel::test]
async fn a_verified_super_admin_still_opens_everything_but_the_users_screen(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.halogen()
        .page::<AdminDashboard>()
        .acting_as(&admin)
        .await
        .assert_ok();
    app.halogen()
        .index::<TourResource>()
        .acting_as(&admin)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn with_the_switch_on_a_verified_user_with_a_role_opens_the_panel_and_one_without_does_not(
    app: Application,
) -> laravel::Result<()> {
    for role in [Role::SuperAdmin, Role::Manager, Role::Staff, Role::Customer] {
        let user = User::factory().role(role).create().await?;

        app.halogen()
            .page::<AdminDashboard>()
            .acting_as(&user)
            .await
            .assert_ok();
    }

    let without_role = User::factory().create().await?;
    let unverified = User::factory().role(Role::Manager).unverified().create().await?;
    for user in [&without_role, &unverified] {
        app.halogen()
            .page::<AdminDashboard>()
            .acting_as(user)
            .await
            .assert_forbidden();
    }
    Ok(())
}
