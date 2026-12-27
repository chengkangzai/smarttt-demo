use laravel::Application;
use laravel::config::mail::MailerConfig;
use laravel::foundation::ApplicationBuilder;
use laravel::head::{Head, Icon, OgType, TwitterCard};

use crate::admin;
use crate::config::Features;
use crate::demo::auto_reset::reset_when_due;
use crate::http::middleware::share_site;
use crate::mail::{Smtp, SmtpTransport};
use crate::models::ActiveUsers;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_config(|config, env| {
            config.mail.add_mailer("smtp", MailerConfig::custom("smtp"));
            // The demo sends no email, whatever the mailer is. The log only writes it down.
            if env.get::<bool>("DEMO_MODE").unwrap_or(false) {
                config.mail.default = "log".into();
            }
        })
        .with_services(|app| {
            app.mail().extend("smtp", async |app, _mailer| {
                Ok(SmtpTransport {
                    smtp: app.config().section::<Smtp>().clone(),
                })
            });
        })
        .booted(async |app| {
            let features = app.config().section::<Features>();
            if features.demo && !features.agency {
                return Err(laravel::Error::msg(
                    "DEMO_MODE needs AGENCY_FEATURES: the demo signs visitors in with roles, and roles exist only when \
                     AGENCY_FEATURES is on. Set AGENCY_FEATURES=true, or turn DEMO_MODE off.",
                ));
            }

            Ok(())
        })
        .with_auth(|auth, _| {
            auth.session::<ActiveUsers>();
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(reset_when_due);
                web.append(share_site);
            });
        })
        .with_head(|head, _| {
            head.defaults(
                Head::new()
                    .canonical()
                    .og_type(OgType::Website)
                    .twitter_card(TwitterCard::Summary)
                    .theme_color("#ffffff")
                    .icon(Icon::new("/favicon.ico"))
                    .apple_touch_icon(Icon::new("/favicon.ico")),
            );
        })
        .with_routing(|routing, _| {
            routing.web(routes::web::routes).health("/up");
        })
        .with_providers(|providers| {
            providers.add(admin::panel());
        })
}

pub fn create() -> Application {
    configure().create()
}
