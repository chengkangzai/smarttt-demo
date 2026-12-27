//! The permission table of SPEC.md, "Users and roles", walked one cell at a time: each role, each area, by a direct
//! request. A request that a role may not make is made all the same, because a hidden button protects nothing.
//!
//! Each list of four answers is for Super Admin, Manager, Staff and Customer, in that order.

use std::future::Future;

use app::admin::actions::{Approve, ApproveSelected, Unapprove, UnapproveSelected};
use app::admin::dashboard::{AdminDashboard, Overview};
use app::admin::pages::{Profile, ProfilePage, SettingsPage};
use app::admin::resources::{FeedbackResource, HighlightResource, TourResource, UserResource};
use app::models::{Feedback, Highlight, Role, Tour, User};
use halogen::action::{DeleteAction, DeleteBulkAction, RestoreAction, RestoreBulkAction};
use halogen::testing::prelude::*;
use laravel::hash;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

const ROLES: [Role; 4] = [Role::SuperAdmin, Role::Manager, Role::Staff, Role::Customer];

/// Makes one user of each role and asks whether `check` finds the request allowed, which it must for exactly the
/// roles in `expected`.
async fn walk<F>(what: &str, expected: [bool; 4], check: impl Fn(User) -> F) -> laravel::Result<()>
where
    F: Future<Output = laravel::Result<bool>>,
{
    for (role, expected) in ROLES.into_iter().zip(expected) {
        let user = User::factory().role(role).create().await?;
        assert_eq!(check(user).await?, expected, "{what}, as {role:?}");
    }

    Ok(())
}

/// A page that opens, or one that is refused. Any other answer is a bug of its own.
fn opened(response: TestResponse) -> bool {
    match response.status().as_u16() {
        200 => true,
        403 | 404 => false,
        other => panic!("expected a page or a refusal, got {other}"),
    }
}

/// A save that holds nothing valid. Past the refusal it is turned back with a 422. A refusal is a 403, a 404 or a
/// redirect that carries a message.
fn went_through(response: TestResponse) -> bool {
    match response.status().as_u16() {
        422 => true,
        302 | 403 | 404 => false,
        other => panic!("expected a validation error or a refusal, got {other}"),
    }
}

fn labels(response: TestResponse) -> Vec<String> {
    let page = response.assert_halogen();
    page.prop("panel.navigation")
        .and_then(|groups| groups.as_array())
        .into_iter()
        .flatten()
        .flat_map(|group| group["items"].as_array().cloned().unwrap_or_default())
        .filter_map(|item| item["label"].as_str().map(str::to_owned))
        .collect()
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn tours_and_highlights(app: Application) -> laravel::Result<()> {
    let panel = || app.halogen();
    let tour = Tour::factory().create().await?;
    let inactive = Tour::factory().inactive().create().await?;
    let deleted = Tour::factory().deleted().create().await?;

    walk("list the tours", [true, true, true, true], |user| async move {
        Ok(opened(panel().index::<TourResource>().acting_as(&user).await))
    })
    .await?;
    walk("view an active tour", [true, true, true, true], |user| async move {
        Ok(opened(panel().show::<TourResource>(tour.id).acting_as(&user).await))
    })
    .await?;
    walk("view an inactive tour", [true, true, true, false], |user| async move {
        Ok(opened(panel().show::<TourResource>(inactive.id).acting_as(&user).await))
    })
    .await?;
    walk("view a deleted tour", [true, true, true, false], |user| async move {
        Ok(opened(panel().show::<TourResource>(deleted.id).acting_as(&user).await))
    })
    .await?;
    walk("open the create form", [true, true, true, false], |user| async move {
        Ok(opened(panel().create::<TourResource>().acting_as(&user).await))
    })
    .await?;
    walk("create a tour", [true, true, true, false], |user| async move {
        let response = panel().store_raw::<TourResource>(json!({})).acting_as(&user).await;
        Ok(went_through(response))
    })
    .await?;
    walk("open the edit form", [true, true, true, false], |user| async move {
        Ok(opened(panel().edit::<TourResource>(tour.id).acting_as(&user).await))
    })
    .await?;
    walk("edit a tour", [true, true, true, false], |user| async move {
        let response = panel()
            .update_raw::<TourResource>(tour.id, json!({"name": ""}))
            .acting_as(&user)
            .await;
        Ok(went_through(response))
    })
    .await?;

    walk("delete a tour", [true, true, true, false], |user| async move {
        let tour = Tour::factory().create().await?;
        panel()
            .call_action::<TourResource, DeleteAction>(tour.id, ())
            .acting_as(&user)
            .await;
        Ok(Tour::find_or_fail(tour.id).await?.deleted_at.is_some())
    })
    .await?;
    walk("restore a tour", [true, true, true, false], |user| async move {
        let tour = Tour::factory().deleted().create().await?;
        panel()
            .call_action::<TourResource, RestoreAction>(tour.id, ())
            .acting_as(&user)
            .await;
        Ok(Tour::find_or_fail(tour.id).await?.deleted_at.is_none())
    })
    .await?;
    walk("delete several tours", [true, true, true, false], |user| async move {
        let tour = Tour::factory().create().await?;
        panel()
            .call_bulk_action::<TourResource, DeleteBulkAction>([tour.id], ())
            .acting_as(&user)
            .await;
        Ok(Tour::find_or_fail(tour.id).await?.deleted_at.is_some())
    })
    .await?;
    walk("restore several tours", [true, true, true, false], |user| async move {
        let tour = Tour::factory().deleted().create().await?;
        panel()
            .call_bulk_action::<TourResource, RestoreBulkAction>([tour.id], ())
            .acting_as(&user)
            .await;
        Ok(Tour::find_or_fail(tour.id).await?.deleted_at.is_none())
    })
    .await?;

    let highlight = Highlight::factory().create().await?;
    walk("list the highlights", [true, true, true, true], |user| async move {
        Ok(opened(panel().index::<HighlightResource>().acting_as(&user).await))
    })
    .await?;
    walk("view a highlight", [true, true, true, true], |user| async move {
        Ok(opened(
            panel().show::<HighlightResource>(highlight.id).acting_as(&user).await,
        ))
    })
    .await?;
    walk("create a highlight", [true, true, true, false], |user| async move {
        let response = panel().store_raw::<HighlightResource>(json!({})).acting_as(&user).await;
        Ok(went_through(response))
    })
    .await?;
    walk("edit a highlight", [true, true, true, false], |user| async move {
        let response = panel()
            .update_raw::<HighlightResource>(highlight.id, json!({"place": ""}))
            .acting_as(&user)
            .await;
        Ok(went_through(response))
    })
    .await?;
    walk("delete a highlight", [true, true, true, false], |user| async move {
        let highlight = Highlight::factory().create().await?;
        panel()
            .call_action::<HighlightResource, DeleteAction>(highlight.id, ())
            .acting_as(&user)
            .await;
        Ok(Highlight::find(highlight.id)
            .await?
            .is_none_or(|highlight| highlight.deleted_at.is_some()))
    })
    .await?;
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn feedback(app: Application) -> laravel::Result<()> {
    let panel = || app.halogen();
    let entry = Feedback::factory().create().await?;
    let text = entry.content.as_str();

    walk("list the feedback", [true, true, true, false], |user| async move {
        Ok(opened(panel().index::<FeedbackResource>().acting_as(&user).await))
    })
    .await?;
    walk("view an entry", [true, true, true, false], |user| async move {
        Ok(opened(
            panel().show::<FeedbackResource>(entry.id).acting_as(&user).await,
        ))
    })
    .await?;
    walk(
        "open the form to add an entry",
        [true, true, true, false],
        |user| async move { Ok(opened(panel().create::<FeedbackResource>().acting_as(&user).await)) },
    )
    .await?;
    walk("add an entry", [true, true, true, false], |user| async move {
        let response = panel().store_raw::<FeedbackResource>(json!({})).acting_as(&user).await;
        Ok(went_through(response))
    })
    .await?;
    walk(
        "edit an entry's text",
        [false, false, false, false],
        |user| async move {
            panel()
                .update_raw::<FeedbackResource>(entry.id, json!({"content": "Changed"}))
                .acting_as(&user)
                .await;
            Ok(Feedback::find_or_fail(entry.id).await?.content != text)
        },
    )
    .await?;
    walk("delete an entry", [true, true, true, false], |user| async move {
        let entry = Feedback::factory().create().await?;
        panel()
            .call_action::<FeedbackResource, DeleteAction>(entry.id, ())
            .acting_as(&user)
            .await;
        Ok(Feedback::find_or_fail(entry.id).await?.deleted_at.is_some())
    })
    .await?;
    walk("restore an entry", [true, true, true, false], |user| async move {
        let entry = Feedback::factory().deleted().create().await?;
        panel()
            .call_action::<FeedbackResource, RestoreAction>(entry.id, ())
            .acting_as(&user)
            .await;
        Ok(Feedback::find_or_fail(entry.id).await?.deleted_at.is_none())
    })
    .await?;
    walk("delete several entries", [true, true, true, false], |user| async move {
        let entry = Feedback::factory().create().await?;
        panel()
            .call_bulk_action::<FeedbackResource, DeleteBulkAction>([entry.id], ())
            .acting_as(&user)
            .await;
        Ok(Feedback::find_or_fail(entry.id).await?.deleted_at.is_some())
    })
    .await?;

    walk("approve an entry", [true, true, false, false], |user| async move {
        let entry = Feedback::factory().create().await?;
        panel()
            .call_action::<FeedbackResource, Approve>(entry.id, ())
            .acting_as(&user)
            .await;
        Ok(Feedback::find_or_fail(entry.id).await?.is_listed)
    })
    .await?;
    walk("unapprove an entry", [true, true, false, false], |user| async move {
        let entry = Feedback::factory().approved().create().await?;
        panel()
            .call_action::<FeedbackResource, Unapprove>(entry.id, ())
            .acting_as(&user)
            .await;
        Ok(!Feedback::find_or_fail(entry.id).await?.is_listed)
    })
    .await?;
    walk(
        "approve several entries",
        [true, true, false, false],
        |user| async move {
            let entry = Feedback::factory().create().await?;
            panel()
                .call_bulk_action::<FeedbackResource, ApproveSelected>([entry.id], ())
                .acting_as(&user)
                .await;
            Ok(Feedback::find_or_fail(entry.id).await?.is_listed)
        },
    )
    .await?;
    walk(
        "unapprove several entries",
        [true, true, false, false],
        |user| async move {
            let entry = Feedback::factory().approved().create().await?;
            panel()
                .call_bulk_action::<FeedbackResource, UnapproveSelected>([entry.id], ())
                .acting_as(&user)
                .await;
            Ok(!Feedback::find_or_fail(entry.id).await?.is_listed)
        },
    )
    .await?;
    Ok(())
}

/// What a form of the Users screen sends for `user`, with `changes` on top.
fn user_form(user: &User, changes: serde_json::Value) -> serde_json::Value {
    let mut form = json!({"name": user.name, "email": user.email, "role": user.role});
    for (key, value) in changes.as_object().into_iter().flatten() {
        form[key] = value.clone();
    }

    form
}

fn new_user(role: Role, by: &User) -> serde_json::Value {
    json!({
        "name": "Newcomer",
        "email": format!("newcomer-{}@example.com", by.id),
        "role": role,
        "password": "a-long-password",
    })
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn users(app: Application) -> laravel::Result<()> {
    let panel = || app.halogen();
    let staff = User::factory().role(Role::Staff).create().await?;
    let boss = User::factory().role(Role::SuperAdmin).create().await?;

    walk("list the users", [true, true, true, false], |user| async move {
        Ok(opened(panel().index::<UserResource>().acting_as(&user).await))
    })
    .await?;
    walk("view a user", [true, true, true, false], |user| async move {
        Ok(opened(panel().show::<UserResource>(staff.id).acting_as(&user).await))
    })
    .await?;
    walk("view a super admin", [true, true, true, false], |user| async move {
        Ok(opened(panel().show::<UserResource>(boss.id).acting_as(&user).await))
    })
    .await?;
    walk("open the create form", [true, true, false, false], |user| async move {
        Ok(opened(panel().create::<UserResource>().acting_as(&user).await))
    })
    .await?;
    walk(
        "open the edit form of a user",
        [true, true, false, false],
        |user| async move { Ok(opened(panel().edit::<UserResource>(staff.id).acting_as(&user).await)) },
    )
    .await?;
    walk(
        "open the edit form of a super admin",
        [true, false, false, false],
        |user| async move { Ok(opened(panel().edit::<UserResource>(boss.id).acting_as(&user).await)) },
    )
    .await?;

    walk("create a user", [true, true, false, false], |user| async move {
        let email = format!("newcomer-{}@example.com", user.id);
        panel()
            .store_raw::<UserResource>(new_user(Role::Staff, &user))
            .acting_as(&user)
            .await;
        User::query().filter(User::email.eq(email.as_str())).exists().await
    })
    .await?;
    walk("create a super admin", [true, false, false, false], |user| async move {
        let email = format!("newcomer-{}@example.com", user.id);
        panel()
            .store_raw::<UserResource>(new_user(Role::SuperAdmin, &user))
            .acting_as(&user)
            .await;
        User::query().filter(User::email.eq(email.as_str())).exists().await
    })
    .await?;

    for (what, target_role, expected) in [
        ("a user", Role::Staff, [true, true, false, false]),
        ("a manager", Role::Manager, [true, true, false, false]),
        ("a super admin", Role::SuperAdmin, [true, false, false, false]),
    ] {
        walk(&format!("edit {what}"), expected, |user| async move {
            let target = User::factory().role(target_role).create().await?;
            panel()
                .update_raw::<UserResource>(target.id, user_form(&target, json!({"name": "Renamed"})))
                .acting_as(&user)
                .await;
            Ok(User::find_or_fail(target.id).await?.name == "Renamed")
        })
        .await?;
        walk(&format!("reset the password of {what}"), expected, |user| async move {
            let target = User::factory().role(target_role).create().await?;
            panel()
                .update_raw::<UserResource>(target.id, user_form(&target, json!({"password": "a-new-password-1"})))
                .acting_as(&user)
                .await;
            Ok(hash::check("a-new-password-1", &User::find_or_fail(target.id).await?.password).await)
        })
        .await?;
        walk(&format!("delete {what}"), expected, |user| async move {
            let target = User::factory().role(target_role).create().await?;
            panel()
                .call_action::<UserResource, DeleteAction>(target.id, ())
                .acting_as(&user)
                .await;
            Ok(User::find_or_fail(target.id).await?.deleted_at.is_some())
        })
        .await?;
        walk(&format!("restore {what}"), expected, |user| async move {
            let target = User::factory().role(target_role).deleted().create().await?;
            panel()
                .call_action::<UserResource, RestoreAction>(target.id, ())
                .acting_as(&user)
                .await;
            Ok(User::find_or_fail(target.id).await?.deleted_at.is_none())
        })
        .await?;
        walk(
            &format!("delete several, {what} among them"),
            expected,
            |user| async move {
                let target = User::factory().role(target_role).create().await?;
                panel()
                    .call_bulk_action::<UserResource, DeleteBulkAction>([target.id], ())
                    .acting_as(&user)
                    .await;
                Ok(User::find_or_fail(target.id).await?.deleted_at.is_some())
            },
        )
        .await?;
        walk(
            &format!("restore several, {what} among them"),
            expected,
            |user| async move {
                let target = User::factory().role(target_role).deleted().create().await?;
                panel()
                    .call_bulk_action::<UserResource, RestoreBulkAction>([target.id], ())
                    .acting_as(&user)
                    .await;
                Ok(User::find_or_fail(target.id).await?.deleted_at.is_none())
            },
        )
        .await?;
    }

    walk(
        "make a user a super admin",
        [true, false, false, false],
        |user| async move {
            let target = User::factory().role(Role::Staff).create().await?;
            panel()
                .update_raw::<UserResource>(target.id, user_form(&target, json!({"role": "super_admin"})))
                .acting_as(&user)
                .await;
            Ok(User::find_or_fail(target.id).await?.role == Some(Role::SuperAdmin))
        },
    )
    .await?;
    walk("change a user's role", [true, true, false, false], |user| async move {
        let target = User::factory().role(Role::Staff).create().await?;
        panel()
            .update_raw::<UserResource>(target.id, user_form(&target, json!({"role": "customer"})))
            .acting_as(&user)
            .await;
        Ok(User::find_or_fail(target.id).await?.role == Some(Role::Customer))
    })
    .await?;
    walk("change the own role", [false, false, false, false], |user| async move {
        let other = if user.role == Some(Role::Customer) {
            "staff"
        } else {
            "customer"
        };
        panel()
            .update_raw::<UserResource>(user.id, user_form(&user, json!({"role": other})))
            .acting_as(&user)
            .await;
        Ok(User::find_or_fail(user.id).await?.role != user.role)
    })
    .await?;
    walk(
        "make themselves a super admin",
        [false, false, false, false],
        |user| async move {
            panel()
                .update_raw::<UserResource>(user.id, user_form(&user, json!({"role": "super_admin"})))
                .acting_as(&user)
                .await;
            Ok(User::find_or_fail(user.id).await?.role != user.role)
        },
    )
    .await?;
    walk("delete themselves", [false, false, false, false], |user| async move {
        panel()
            .call_action::<UserResource, DeleteAction>(user.id, ())
            .acting_as(&user)
            .await;
        Ok(User::find_or_fail(user.id).await?.deleted_at.is_some())
    })
    .await?;
    walk(
        "delete several, themselves among them",
        [false, false, false, false],
        |user| async move {
            let other = User::factory().role(Role::Customer).create().await?;
            panel()
                .call_bulk_action::<UserResource, DeleteBulkAction>([user.id, other.id], ())
                .acting_as(&user)
                .await;
            Ok(User::find_or_fail(user.id).await?.deleted_at.is_some())
        },
    )
    .await?;
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn site_settings_and_the_profile(app: Application) -> laravel::Result<()> {
    let panel = || app.halogen();

    walk(
        "open the site settings",
        [true, true, false, false],
        |user| async move { Ok(opened(panel().page::<SettingsPage>().acting_as(&user).await)) },
    )
    .await?;
    walk(
        "save the site settings",
        [true, true, false, false],
        |user| async move {
            let response = panel().submit::<SettingsPage>(FormData::new()).acting_as(&user).await;
            Ok(went_through(response))
        },
    )
    .await?;

    walk("open the profile", [true, true, true, true], |user| async move {
        Ok(opened(panel().page::<ProfilePage>().acting_as(&user).await))
    })
    .await?;
    walk("change the own name", [true, true, true, true], |user| async move {
        panel()
            .submit::<ProfilePage>(FormData::new().set(Profile::name, "A New Name"))
            .acting_as(&user)
            .await;
        Ok(User::find_or_fail(user.id).await?.name == "A New Name")
    })
    .await?;
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_dashboard_counts_all_for_staff_and_active_tours_for_a_customer(app: Application) -> laravel::Result<()> {
    Tour::factory().count(2).create().await?;
    Tour::factory().inactive().create().await?;
    Tour::factory().deleted().create().await?;
    Feedback::factory().count(2).create().await?;

    let everything = (
        vec![
            "Active tours",
            "All tours",
            "Feedback waiting for approval",
            "Departures in the next 30 days",
            "Bookings with a balance to pay",
            "Received this month",
        ],
        vec![json!(2), json!(3), json!(2), json!(0), json!(0), json!("RM 0")],
    );
    for role in [Role::SuperAdmin, Role::Manager, Role::Staff, Role::Customer] {
        let user = User::factory().role(role).create().await?;
        let overview = app
            .halogen()
            .page::<AdminDashboard>()
            .acting_as(&user)
            .await
            .assert_halogen()
            .widget_data::<Overview>()
            .await;
        let labels: Vec<_> = overview.stats.iter().map(|stat| stat.label.as_str()).collect();
        let counts: Vec<_> = overview.stats.iter().map(|stat| stat.value.clone()).collect();

        if role == Role::Customer {
            assert_eq!(
                (labels, counts),
                (vec!["Active tours", "Your bookings"], vec![json!(2), json!(0)]),
                "{role:?}"
            );
        } else {
            assert_eq!((labels, counts), everything, "{role:?}");
        }
    }
    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn each_role_sees_its_own_menu_and_nothing_else(app: Application) -> laravel::Result<()> {
    let expected = [
        (
            Role::SuperAdmin,
            vec![
                "Tours",
                "Packages",
                "Flights",
                "Bookings",
                "Feedback",
                "Users",
                "Site settings",
                "Activity",
            ],
        ),
        (
            Role::Manager,
            vec![
                "Tours",
                "Packages",
                "Flights",
                "Bookings",
                "Feedback",
                "Users",
                "Site settings",
                "Activity",
            ],
        ),
        (
            Role::Staff,
            vec!["Tours", "Packages", "Flights", "Bookings", "Feedback", "Users"],
        ),
        (Role::Customer, vec!["Tours", "Packages", "Bookings"]),
    ];

    for (role, items) in expected {
        let user = User::factory().role(role).create().await?;
        let response = app.halogen().page::<AdminDashboard>().acting_as(&user).await;
        assert_eq!(labels(response), items, "{role:?}");
    }
    Ok(())
}
