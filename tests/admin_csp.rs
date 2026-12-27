use laravel::testing::prelude::*;

const BUCKET: &str = r#"[{"disk":"public","bucket":"ashween","endpoint":"https://objects.example.com","access_key_id":"id","access_key_secret":"secret","url":"https://ashween-public.laravel.cloud","is_default":false}]"#;

fn app_with_a_public_bucket() -> Application {
    app::testing::configure()
        .with_env("LARAVEL_CLOUD_DISK_CONFIG", BUCKET)
        .create()
}

fn image_sources(policy: &str) -> Vec<String> {
    policy
        .split(';')
        .map(str::trim)
        .find_map(|directive| directive.strip_prefix("img-src "))
        .map(|sources| sources.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default()
}

#[laravel::test(app = app_with_a_public_bucket)]
async fn the_panel_allows_images_from_the_public_buckets_host(app: Application) {
    let response = app.get("/admin/login").await;
    let policy = response
        .header("content-security-policy")
        .expect("the panel sends a policy");

    let sources = image_sources(policy);
    assert!(
        sources.contains(&"https://ashween-public.laravel.cloud".to_owned()),
        "{policy}"
    );
    assert!(sources.contains(&"'self'".to_owned()), "{policy}");
    assert!(!policy.contains('*'), "no wildcard host: {policy}");
}

#[laravel::test]
async fn without_a_bucket_the_panel_loads_images_from_itself_only(app: Application) {
    let response = app.get("/admin/login").await;
    let policy = response
        .header("content-security-policy")
        .expect("the panel sends a policy");

    assert!(
        !image_sources(policy).iter().any(|source| source.contains("https://")),
        "{policy}"
    );
}
