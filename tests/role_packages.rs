//! `Role::may` holds the permission table for packages and flights, and nothing else decides it. Each answer is for
//! Super Admin, Manager, Staff and Customer, in that order.

use app::models::{Action, Area, Role, User};
use laravel::testing::prelude::*;

const ROLES: [Role; 4] = [Role::SuperAdmin, Role::Manager, Role::Staff, Role::Customer];
const EVERYTHING: [Action; 8] = [
    Action::List,
    Action::View,
    Action::Create,
    Action::Update,
    Action::Delete,
    Action::Restore,
    Action::Approve,
    Action::SeeHidden,
];

fn answers(area: Area, action: Action) -> [bool; 4] {
    ROLES.map(|role| role.may(area, action))
}

#[test]
fn everyone_but_a_customer_does_everything_with_packages() {
    for action in EVERYTHING {
        let customer = matches!(action, Action::List | Action::View);
        assert_eq!(
            answers(Area::Packages, action),
            [true, true, true, customer],
            "{action:?}"
        );
    }
}

#[test]
fn a_customer_does_nothing_with_flights_and_the_others_everything() {
    for action in EVERYTHING {
        assert_eq!(answers(Area::Flights, action), [true, true, true, false], "{action:?}");
    }
}

#[laravel::test]
async fn a_user_with_the_switch_on_gets_the_answer_of_their_role(_app: Application) -> laravel::Result<()> {
    for role in ROLES {
        let user = User::factory().role(role).create().await?;
        for area in [Area::Packages, Area::Flights] {
            for action in EVERYTHING {
                assert_eq!(
                    user.may(area, action),
                    role.may(area, action),
                    "{role:?} {area:?} {action:?}"
                );
            }
        }
    }

    Ok(())
}
