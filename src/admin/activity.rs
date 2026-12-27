//! The panel's activity log, which only the agency site and the demo keep.

use halogen::{NavigationItem, Panel, Plugin, schema};

use crate::config::Features;
use crate::models::{ActivityEntry, User};
use crate::policies::AdminPolicy;

/// Adds the log and its page when the site has `AGENCY_FEATURES`. A plugin reads the switch when the panel boots, once
/// for each application, which `admin::panel()` can't, since it is built before the environment is read.
#[derive(Default)]
pub struct ActivityPlugin;

impl Plugin<User> for ActivityPlugin {
    const ID: &'static str = "activity";
    const SCHEMA: u32 = schema::VERSION;
    type Config = Features;

    fn register(&self, panel: Panel<User>, features: &Features) -> Panel<User> {
        if !features.agency {
            return panel;
        }

        panel
            .activity_log::<ActivityEntry>()
            .activity_log_page(AdminPolicy::view_activity)
            .navigation_item(NavigationItem::activity())
    }
}
