//! The password hash never reaches a page, a log or an error.

use app::admin::resources::UserResource;
use app::models::{Role, User};
use halogen::action::DeleteAction;
use halogen::testing::prelude::*;
use laravel::testing::prelude::*;
use serde_json::json;

fn assert_no_hash(what: &str, text: &str, user: &User) {
    assert!(!text.contains(user.password.as_str()), "{what} shows a password hash");
    assert!(
        !text.contains("$2y$") && !text.contains("$2b$"),
        "{what} shows a bcrypt hash"
    );
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn no_page_of_the_users_screen_shows_a_hash(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let target = User::factory().role(Role::Staff).create().await?;
    let panel = app.halogen();

    for (what, response) in [
        ("the list", panel.index::<UserResource>().acting_as(&admin).await),
        (
            "the view page",
            panel.show::<UserResource>(target.id).acting_as(&admin).await,
        ),
        (
            "the create form",
            panel.create::<UserResource>().acting_as(&admin).await,
        ),
        (
            "the edit form",
            panel.edit::<UserResource>(target.id).acting_as(&admin).await,
        ),
        ("the search", panel.global_search(&target.name).acting_as(&admin).await),
    ] {
        response.assert_ok();
        assert_no_hash(what, &response.text(), &target);
        assert_no_hash(what, &response.text(), &admin);
    }
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_refused_or_invalid_request_does_not_echo_a_hash(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let manager = User::factory().role(Role::Manager).create().await?;
    let panel = app.halogen();

    let invalid = panel
        .update_raw::<UserResource>(
            manager.id,
            json!({"name": "", "email": "nope", "role": "emperor", "password": "x"}),
        )
        .acting_as(&admin)
        .await;
    assert_no_hash("an invalid save", &invalid.text(), &manager);

    let refused = panel
        .call_action::<UserResource, DeleteAction>(admin.id, ())
        .acting_as(&admin)
        .await;
    assert_no_hash("a refused delete", &refused.text(), &admin);
    Ok(())
}

#[laravel::test]
async fn a_user_prints_and_serializes_without_its_hash(_app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    assert_no_hash("its debug output", &format!("{user:?}"), &user);
    assert_no_hash("its JSON", &serde_json::to_string(&user).unwrap(), &user);
    Ok(())
}
