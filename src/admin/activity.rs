//! The panel's activity log and its page.

use halogen::{NavigationItem, Panel, Plugin, schema};

use crate::models::{ActivityEntry, User};
use crate::policies::AdminPolicy;

/// Adds the log, its page and its menu item.
#[derive(Default)]
pub struct ActivityPlugin;

impl Plugin<User> for ActivityPlugin {
    const ID: &'static str = "activity";
    const SCHEMA: u32 = schema::VERSION;
    type Config = ();

    fn register(&self, panel: Panel<User>, _config: &()) -> Panel<User> {
        panel
            .activity_log::<ActivityEntry>()
            .activity_log_page(AdminPolicy::view_activity)
            .navigation_item(NavigationItem::activity())
    }
}
