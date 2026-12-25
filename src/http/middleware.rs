use laravel::head::{self, Head};
use laravel::http::{Next, Request, Response, middleware};
use laravel::{lang, view};

use crate::config::Features;
use crate::demo;
use crate::models::Setting;

pub const LOCALES: [&str; 3] = ["en", "zh", "ms"];

/// Picks the visitor's language and shares the site settings with every page.
#[middleware]
pub async fn share_site(request: Request, next: Next) -> laravel::Result<Response> {
    let setting = Setting::current().await?;
    let locale = request
        .session()?
        .get::<String>("locale")
        .filter(|locale| LOCALES.contains(&locale.as_str()))
        .unwrap_or_else(|| setting.default_language.clone());
    lang::set_locale(locale.as_str());

    head::merge(
        Head::new()
            .exact_title(&setting.site_name)
            .og_site_name(&setting.site_name)
            .og_locale(&locale),
    );
    if let Some(notice) = demo::notice::text().await? {
        view::share("demo_notice", notice);
        head::merge(Head::new().hidden_from_robots());
    }
    view::share("setting", setting);
    view::share("locale", locale);
    view::share("demo", Features::demo());

    Ok(next.run(request).await)
}
