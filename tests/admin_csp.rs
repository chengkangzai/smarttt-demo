use laravel::testing::prelude::*;

fn image_sources(policy: &str) -> Vec<String> {
    policy
        .split(';')
        .map(str::trim)
        .find_map(|directive| directive.strip_prefix("img-src "))
        .map(|sources| sources.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default()
}

#[laravel::test]
async fn the_panel_loads_images_from_itself_only(app: Application) {
    let response = app.get("/admin/login").await;
    let policy = response
        .header("content-security-policy")
        .expect("the panel sends a policy");

    assert!(
        !image_sources(policy).iter().any(|source| source.contains("https://")),
        "{policy}"
    );
}
