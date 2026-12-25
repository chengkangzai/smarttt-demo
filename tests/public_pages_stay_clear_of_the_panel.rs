use laravel::testing::prelude::*;

#[laravel::test]
async fn the_public_pages_load_nothing_of_the_panel(app: Application) {
    for path in ["/"] {
        let page = app.get(path).await.assert_ok().text();
        let page = page.to_lowercase();

        assert!(!page.contains("halogen"), "{path} mentions the panel");
    }
}
