use app::admin::dashboard::AdminDashboard;
use app::models::{Role, User};
use halogen::testing::prelude::*;
use laravel::testing::prelude::*;

#[laravel::test]
async fn a_guest_is_sent_to_the_login_page(app: Application) {
    app.halogen()
        .page::<AdminDashboard>()
        .await
        .assert_redirect_to("/admin/login");
}

#[laravel::test]
async fn a_verified_user_who_is_not_an_admin_is_refused(app: Application) -> laravel::Result<()> {
    let visitor = User::factory().create().await?;

    app.halogen()
        .page::<AdminDashboard>()
        .acting_as(&visitor)
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn an_admin_with_an_unverified_email_is_refused(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().unverified().create().await?;

    app.halogen()
        .page::<AdminDashboard>()
        .acting_as(&admin)
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn a_verified_admin_opens_the_panel(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.halogen()
        .page::<AdminDashboard>()
        .acting_as(&admin)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn a_verified_user_with_a_role_opens_the_panel_and_one_without_does_not(app: Application) -> laravel::Result<()> {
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
