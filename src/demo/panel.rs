//! The demo's pieces of the panel: the buttons of the login page and the notice at the top of every page.

use halogen::{AssetModule, CustomElements, HookComponent, Panel, Plugin, RenderHook, schema};
use serde::Serialize;

use crate::config::Features;
use crate::models::User;

/// Both pieces fetch what they show, so they take no data.
#[derive(Serialize)]
pub struct NoProps {}

pub struct DemoSignIn;

impl HookComponent for DemoSignIn {
    const COMPONENT: &'static str = "DemoSignIn";
    type Props = NoProps;
}

pub struct DemoNotice;

impl HookComponent for DemoNotice {
    const COMPONENT: &'static str = "DemoNotice";
    type Props = NoProps;
}

/// Adds both pieces, and only to the demo, so that another site's panel loads nothing of it.
#[derive(Default)]
pub struct DemoPlugin;

impl Plugin<User> for DemoPlugin {
    const ID: &'static str = "demo";
    const SCHEMA: u32 = schema::VERSION;
    type Config = Features;

    fn register(&self, panel: Panel<User>, features: &Features) -> Panel<User> {
        if !features.demo {
            return panel;
        }

        panel
            .render_hook::<DemoSignIn>(RenderHook::LoginFormBefore, NoProps {})
            .render_hook::<DemoNotice>(RenderHook::ContentBefore, NoProps {})
            .asset_module(
                AssetModule::new(CustomElements, "/halogen/elements.js")
                    .schema(schema::VERSION)
                    .components(["DemoSignIn", "DemoNotice"]),
            )
    }
}
