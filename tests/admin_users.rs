use app::admin::dashboard::AdminDashboard;
use app::admin::resources::UserResource;
use app::models::{Role, User};
use halogen::action::{DeleteAction, RestoreAction};
use halogen::testing::prelude::*;
use laravel::hash;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

fn newcomer() -> serde_json::Value {
    json!({
        "name": "Mei Ling",
        "email": "mei@example.com",
        "role": "staff",
        "password": "a-long-password",
    })
}

async fn user_named(email: &str) -> laravel::Result<Option<User>> {
    User::query().filter(User::email.eq(email)).first().await
}

#[laravel::test]
async fn without_the_switch_the_users_addresses_are_not_found_even_for_a_super_admin(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let other = User::factory().role(Role::Staff).create().await?;
    let panel = app.halogen();

    panel.index::<UserResource>().acting_as(&admin).await.assert_not_found();
    panel
        .create::<UserResource>()
        .acting_as(&admin)
        .await
        .assert_not_found();
    panel
        .show::<UserResource>(other.id)
        .acting_as(&admin)
        .await
        .assert_not_found();
    panel
        .edit::<UserResource>(other.id)
        .acting_as(&admin)
        .await
        .assert_not_found();
    panel
        .store_raw::<UserResource>(newcomer())
        .acting_as(&admin)
        .await
        .assert_not_found();
    panel
        .update_raw::<UserResource>(other.id, json!({"name": "Renamed"}))
        .acting_as(&admin)
        .await
        .assert_not_found();
    panel
        .call_action::<UserResource, DeleteAction>(other.id, ())
        .acting_as(&admin)
        .await
        .assert_not_found();
    assert!(user_named("mei@example.com").await?.is_none());
    assert!(User::find_or_fail(other.id).await?.deleted_at.is_none());
    Ok(())
}

#[laravel::test]
async fn without_the_switch_users_is_not_in_the_menu_or_in_the_search(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    create!(User::factory().role(Role::Staff) { name: "Findable Person" }).await?;

    let page = app
        .halogen()
        .page::<AdminDashboard>()
        .acting_as(&admin)
        .await
        .assert_halogen();
    let menu = serde_json::to_string(&page.prop("panel.navigation")).unwrap();
    assert!(!menu.contains("Users") && !menu.contains("/admin/users"), "{menu}");

    // With nothing else to search, the search itself may not exist.
    let search = app.halogen::<User>().global_search("Findable").acting_as(&admin).await;
    if search.status() != 404 {
        search
            .assert_global_search()
            .assert_global_search_group_missing::<UserResource>();
    }
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn with_the_switch_users_is_in_the_search_for_whoever_may_list_it(app: Application) -> laravel::Result<()> {
    let found = create!(User::factory().role(Role::Customer) { name: "Findable Person" }).await?;

    for (role, sees) in [
        (Role::SuperAdmin, true),
        (Role::Manager, true),
        (Role::Staff, true),
        (Role::Customer, false),
    ] {
        let viewer = User::factory().role(role).create().await?;
        let search = app
            .halogen::<User>()
            .global_search("Findable")
            .acting_as(&viewer)
            .await
            .assert_global_search();
        if sees {
            search.assert_global_search_result::<UserResource>(found.id);
        } else {
            search.assert_global_search_group_missing::<UserResource>();
        }
    }
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_list_searches_by_name_and_email_and_filters_by_role(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let mei = create!(User::factory().role(Role::Staff) { name: "Mei Ling", email: "mei@example.com" }).await?;
    let raj = create!(User::factory().role(Role::Customer) { name: "Raj Kumar", email: "raj@example.com" }).await?;
    let gone = create!(User::factory().role(Role::Staff).deleted() { name: "Gone Person" }).await?;

    app.halogen()
        .index::<UserResource>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .assert_can_see_table_records([&mei.id, &raj.id, &admin.id])
        .assert_can_not_see_table_records([&gone.id]);
    for (search, found, other) in [("Mei", &mei, &raj), ("raj@example", &raj, &mei)] {
        app.halogen()
            .search(search)
            .index::<UserResource>()
            .acting_as(&admin)
            .await
            .assert_halogen()
            .assert_can_see_table_records([&found.id])
            .assert_can_not_see_table_records([&other.id]);
    }
    app.halogen()
        .filter(User::role, "customer")
        .index::<UserResource>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .assert_can_see_table_records([&raj.id])
        .assert_can_not_see_table_records([&mei.id, &admin.id]);
    app.halogen()
        .filter_named("trashed", "0")
        .index::<UserResource>()
        .acting_as(&admin)
        .await
        .assert_halogen()
        .assert_can_see_table_records([&gone.id])
        .assert_can_not_see_table_records([&mei.id]);
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_user_made_here_is_verified_and_has_the_password_that_was_typed(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.halogen()
        .store_raw::<UserResource>(newcomer())
        .acting_as(&admin)
        .await
        .assert_redirect();

    let mei = user_named("mei@example.com").await?.expect("the user was created");
    assert_eq!((mei.name.as_str(), mei.role), ("Mei Ling", Some(Role::Staff)));
    assert!(mei.email_verified_at.is_some(), "a user made here is verified");
    assert!(hash::check("a-long-password", &mei.password).await);
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_password_is_required_on_create_and_the_email_must_be_new(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    create!(User::factory() { email: "taken@example.com" }).await?;
    let panel = app.halogen();

    for body in [
        json!({"name": "Mei", "email": "mei@example.com", "role": "staff"}),
        json!({"name": "Mei", "email": "taken@example.com", "role": "staff", "password": "a-long-password"}),
        json!({"name": "Mei", "email": "mei@example.com", "role": "emperor", "password": "a-long-password"}),
        json!({"name": "", "email": "mei@example.com", "role": "staff", "password": "a-long-password"}),
    ] {
        panel
            .store_raw::<UserResource>(body)
            .acting_as(&admin)
            .await
            .assert_unprocessable();
    }
    assert!(user_named("mei@example.com").await?.is_none());
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn an_empty_password_on_edit_keeps_the_hash_and_a_typed_one_replaces_it(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let target = create!(User::factory().role(Role::Staff) { name: "Old Name", email: "old@example.com" }).await?;
    let panel = app.halogen();
    let body =
        |password: &str| json!({"name": "New Name", "email": "old@example.com", "role": "staff", "password": password});

    panel
        .update_raw::<UserResource>(target.id, body(""))
        .acting_as(&admin)
        .await
        .assert_redirect();
    let saved = User::find_or_fail(target.id).await?;
    assert_eq!(saved.name, "New Name");
    assert!(
        hash::check("password", &saved.password).await,
        "the password is still the old one"
    );

    panel
        .update_raw::<UserResource>(target.id, body("a-new-password-1"))
        .acting_as(&admin)
        .await
        .assert_redirect();
    let saved = User::find_or_fail(target.id).await?;
    assert!(hash::check("a-new-password-1", &saved.password).await);
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_user_is_deleted_and_restored_not_removed(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let target = User::factory().role(Role::Staff).create().await?;
    let panel = app.halogen();

    panel
        .call_action::<UserResource, DeleteAction>(target.id, ())
        .acting_as(&admin)
        .await;
    assert!(User::find_or_fail(target.id).await?.deleted_at.is_some());

    panel
        .call_action::<UserResource, RestoreAction>(target.id, ())
        .acting_as(&admin)
        .await;
    assert!(User::find_or_fail(target.id).await?.deleted_at.is_none());
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn a_request_with_columns_the_form_does_not_have_cannot_set_them(app: Application) -> laravel::Result<()> {
    let manager = User::factory().role(Role::Manager).create().await?;
    let target = create!(User::factory().role(Role::Staff) { email: "target@example.com" }).await?;
    let panel = app.halogen();

    panel
        .update_raw::<UserResource>(
            target.id,
            json!({
                "name": "Renamed", "email": "target@example.com", "role": "staff",
                "email_verified_at": null, "deleted_at": "2020-01-01 00:00:00", "remember_token": "x",
                "is_admin": true, "id": 99999,
            }),
        )
        .acting_as(&manager)
        .await;
    let saved = User::find_or_fail(target.id).await?;
    assert_eq!(saved.name, "Renamed");
    assert!(saved.email_verified_at.is_some() && saved.deleted_at.is_none() && saved.remember_token.is_none());

    let mut new_user = newcomer();
    new_user["email_verified_at"] = json!(null);
    new_user["deleted_at"] = json!("2020-01-01 00:00:00");
    panel
        .store_raw::<UserResource>(new_user)
        .acting_as(&manager)
        .await
        .assert_redirect();
    let mei = user_named("mei@example.com").await?.expect("the user was created");
    assert!(mei.email_verified_at.is_some() && mei.deleted_at.is_none());
    Ok(())
}
