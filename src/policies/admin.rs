use laravel::auth::policy;

use crate::models::{Action, Area, User};

pub struct AdminPolicy;

/// Only verified users with a role open the panel. Without `AGENCY_FEATURES` only a super admin has a role that counts.
#[policy]
impl AdminPolicy {
    pub fn view_panel(user: &User) -> bool {
        user.may(Area::Dashboard, Action::View)
    }

    pub fn edit_profile(user: &User) -> bool {
        user.may(Area::Profile, Action::Update)
    }

    pub fn view_activity(user: &User) -> bool {
        user.may(Area::Activity, Action::View)
    }
}
