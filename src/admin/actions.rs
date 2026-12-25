use halogen::events::ActionChange;
use halogen::{Action, ActionDefinition, ActionResult, BulkAction, Icon, ResourceHooks, action};
use laravel::auth::Access;

use crate::admin::resources::FeedbackResource;
use crate::models::{Action as Permission, Area, Feedback, User};

/// Lists or unlists one piece of feedback, and reports the change, which the action's own run doesn't see.
async fn list(feedback: &mut Feedback, listed: bool) -> laravel::Result<()> {
    let before = feedback.is_listed;
    feedback.update().is_listed(listed).await?;
    action::changed(ActionChange::new("is_listed", "Listed on the site", before, listed))
}

/// Lists the feedback on the home page.
#[derive(Action)]
pub struct Approve;

impl<R: ResourceHooks<Model = Feedback, User = User>> Action<R> for Approve {
    type Input = ();

    fn definition(definition: ActionDefinition<Feedback, ()>) -> ActionDefinition<Feedback, ()> {
        definition.icon(Icon::Check)
    }

    async fn authorize(user: &User, feedback: &Feedback) -> laravel::Result<Access> {
        Ok(if !user.may(Area::Feedback, Permission::Approve) {
            Access::deny("You may not approve or unapprove feedback.")
        } else if feedback.is_listed {
            Access::deny("It is already approved.")
        } else {
            Access::allow()
        })
    }

    async fn handle(feedback: &mut Feedback, _user: &User, _input: ()) -> laravel::Result<ActionResult> {
        list(feedback, true).await?;
        Ok(ActionResult::success("Feedback approved."))
    }
}

/// Takes the feedback off the home page.
#[derive(Action)]
pub struct Unapprove;

impl<R: ResourceHooks<Model = Feedback, User = User>> Action<R> for Unapprove {
    type Input = ();

    fn definition(definition: ActionDefinition<Feedback, ()>) -> ActionDefinition<Feedback, ()> {
        definition.icon(Icon::X)
    }

    async fn authorize(user: &User, feedback: &Feedback) -> laravel::Result<Access> {
        Ok(if !user.may(Area::Feedback, Permission::Approve) {
            Access::deny("You may not approve or unapprove feedback.")
        } else if feedback.is_listed {
            Access::allow()
        } else {
            Access::deny("It is not approved.")
        })
    }

    async fn handle(feedback: &mut Feedback, _user: &User, _input: ()) -> laravel::Result<ActionResult> {
        list(feedback, false).await?;
        Ok(ActionResult::success("Feedback taken off the site."))
    }
}

/// Lists every selected entry that is waiting, and skips the ones already listed.
#[derive(Action)]
pub struct ApproveSelected;

impl BulkAction<FeedbackResource> for ApproveSelected {
    type Input = ();

    fn definition(definition: ActionDefinition<Feedback>) -> ActionDefinition<Feedback> {
        definition
            .label("Approve")
            .icon(Icon::Check)
            .deselect_records_after_completion()
    }

    async fn authorize(user: &User, feedback: &Feedback) -> laravel::Result<Access> {
        Ok(if !user.may(Area::Feedback, Permission::Approve) {
            Access::deny("You may not approve or unapprove feedback.")
        } else if feedback.is_listed {
            Access::deny("It is already approved.")
        } else {
            Access::allow()
        })
    }

    async fn handle(feedback: &mut Feedback, _user: &User, _input: &()) -> laravel::Result<()> {
        list(feedback, true).await
    }
}

/// Takes every selected entry off the home page, and skips the ones that are not listed.
#[derive(Action)]
pub struct UnapproveSelected;

impl BulkAction<FeedbackResource> for UnapproveSelected {
    type Input = ();

    fn definition(definition: ActionDefinition<Feedback>) -> ActionDefinition<Feedback> {
        definition
            .label("Unapprove")
            .icon(Icon::X)
            .deselect_records_after_completion()
    }

    async fn authorize(user: &User, feedback: &Feedback) -> laravel::Result<Access> {
        Ok(if !user.may(Area::Feedback, Permission::Approve) {
            Access::deny("You may not approve or unapprove feedback.")
        } else if feedback.is_listed {
            Access::allow()
        } else {
            Access::deny("It is not approved.")
        })
    }

    async fn handle(feedback: &mut Feedback, _user: &User, _input: &()) -> laravel::Result<()> {
        list(feedback, false).await
    }
}
