use app::models::Setting;
use laravel::testing::prelude::*;

#[laravel::test]
async fn settings_fall_back_to_safe_defaults_without_a_row(_app: Application) -> laravel::Result<()> {
    let setting = Setting::current().await?;

    assert_eq!(setting.default_language, "en");
    assert!(setting.multi_language_enable);
    assert!(!setting.facebook_enable);
    assert!(!setting.instagram_enable);
    assert!(!setting.whatsapp_enable);
    assert!(!setting.twitter_enable);
    assert_eq!(setting.company_address, None);

    Ok(())
}

#[laravel::test]
async fn settings_load_the_single_row(_app: Application) -> laravel::Result<()> {
    Setting::factory()
        .state(|setting, _| setting.site_name("Ashween Travel").default_language("ms"))
        .create()
        .await?;

    let setting = Setting::current().await?;

    assert_eq!(setting.site_name, "Ashween Travel");
    assert_eq!(setting.default_language, "ms");

    Ok(())
}
