//! Without `AGENCY_FEATURES` Ashween's panel, dashboard and assets are as they were: packages and flights leave no
//! trace in them.

use app::admin::dashboard::{AdminDashboard, Overview};
use app::models::User;
use halogen::testing::prelude::*;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_menu_and_the_dashboard_are_what_they_were(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    let page = app.halogen().page::<AdminDashboard>().acting_as(&admin).await;
    let page = page.assert_halogen();
    let menu: Vec<String> = page
        .prop("panel.navigation")
        .and_then(|groups| groups.as_array())
        .into_iter()
        .flatten()
        .flat_map(|group| group["items"].as_array().cloned().unwrap_or_default())
        .filter_map(|item| item["label"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(menu, ["Tours", "Feedback", "Site settings"]);

    let overview = page.widget_data::<Overview>().await;
    let labels: Vec<_> = overview.stats.iter().map(|stat| stat.label.as_str()).collect();
    assert_eq!(labels, ["Active tours", "All tours", "Feedback waiting for approval"]);

    let creatable = serde_json::to_string(&page.prop("panel.creatableResources")).unwrap();
    for word in ["package", "flight"] {
        assert!(
            !creatable.contains(word),
            "the panel offers to create a {word}: {creatable}"
        );
    }

    Ok(())
}

/// The bundles that Ashween's pages load: the files of the `app` entry in the Vite manifest.
fn ashween_bundles() -> String {
    let dir = format!("{}/public/build", env!("CARGO_MANIFEST_DIR"));
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    let entry = &manifest["resources/js/app.ts"];
    let files = std::iter::once(entry["file"].as_str().unwrap()).chain(
        entry["css"]
            .as_array()
            .unwrap()
            .iter()
            .map(|file| file.as_str().unwrap()),
    );

    files
        .map(|file| std::fs::read_to_string(format!("{dir}/{file}")).unwrap())
        .collect()
}

#[test]
fn ashweens_built_css_and_js_hold_nothing_of_the_departures() {
    let ashween = ashween_bundles();

    for selector in ["departure", "cell-price", "board-priced", "no-departures", "fares"] {
        assert!(!ashween.contains(selector), "Ashween's bundle holds {selector}");
    }

    // The demo's own stylesheet does hold them, so the check above looks at something.
    let dir = format!("{}/public/build", env!("CARGO_MANIFEST_DIR"));
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    let demo_css = manifest["resources/js/smarttt.ts"]["css"][0].as_str().unwrap();
    assert!(
        std::fs::read_to_string(format!("{dir}/{demo_css}"))
            .unwrap()
            .contains("departure")
    );
}
