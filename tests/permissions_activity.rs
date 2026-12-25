//! The permission table's row "Activity log": Super Admin and Manager view it, nobody else does anything with it.

use app::models::{Action, Area, Role, User};
use laravel::testing::prelude::*;

const ACTIONS: [Action; 8] = [
    Action::List,
    Action::View,
    Action::Create,
    Action::Update,
    Action::Delete,
    Action::Restore,
    Action::Approve,
    Action::SeeHidden,
];

#[test]
fn only_super_admin_and_manager_view_the_log() {
    for (role, expected) in [
        (Role::SuperAdmin, true),
        (Role::Manager, true),
        (Role::Staff, false),
        (Role::Customer, false),
    ] {
        for action in ACTIONS {
            let allowed = expected && action == Action::View;
            assert_eq!(role.may(Area::Activity, action), allowed, "{role:?} {action:?}");
        }
    }
}

#[laravel::test]
async fn a_user_view_follows_the_role(_app: Application) -> laravel::Result<()> {
    for (role, expected) in [
        (Role::SuperAdmin, true),
        (Role::Manager, true),
        (Role::Staff, false),
        (Role::Customer, false),
    ] {
        let user = User::factory().role(role).create().await?;
        assert_eq!(user.may(Area::Activity, Action::View), expected, "{role:?}");
    }

    Ok(())
}
