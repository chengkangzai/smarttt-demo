use laravel::auth::policy;
use laravel::db::Json;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Action, Area, User};

#[model]
#[derive(Default)]
pub struct Setting {
    pub id: u64,
    pub site_name: String,
    pub company_phone: String,
    pub company_email: String,
    pub company_address: Option<String>,
    #[default]
    pub default_language: String,
    #[default]
    pub multi_language_enable: bool,
    #[default]
    pub facebook_enable: bool,
    #[default]
    pub facebook_link: String,
    #[default]
    pub instagram_enable: bool,
    #[default]
    pub instagram_link: String,
    #[default]
    pub whatsapp_enable: bool,
    #[default]
    pub whatsapp_link: String,
    #[default]
    pub twitter_enable: bool,
    #[default]
    pub twitter_link: String,
    /// The names a tour may be filed under, in the order the form offers them.
    #[default]
    pub tour_categories: Json<Vec<String>>,
    /// What a new tour starts with.
    #[default]
    pub default_tour_days: u32,
    #[default]
    pub default_tour_nights: u32,
    #[default]
    pub default_tour_active: bool,
    /// What a deposit costs for each guest, in sen.
    #[default]
    pub deposit_per_guest_sen: u32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Setting {
    /// The single settings row, or safe defaults when it does not exist yet.
    pub async fn current() -> laravel::Result<Setting> {
        let row = Setting::query().order_by(Setting::id).first().await?;

        Ok(row.unwrap_or_else(|| Setting {
            site_name: "Ashween Travel".into(),
            default_language: "en".into(),
            multi_language_enable: true,
            tour_categories: Json(
                ["Asia", "Exotic", "Europe", "Southeast Asia"]
                    .map(String::from)
                    .to_vec(),
            ),
            default_tour_days: 3,
            default_tour_nights: 4,
            default_tour_active: true,
            deposit_per_guest_sen: 20_000,
            ..Setting::default()
        }))
    }
}

/// Who edits the site settings comes from the permission table.
pub struct SettingsPolicy;

#[policy]
impl SettingsPolicy {
    pub fn update(user: &User) -> bool {
        user.may(Area::Settings, Action::Update)
    }
}

#[factory(Setting)]
pub struct SettingFactory;

impl SettingFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Setting> {
        create!(Setting {
            site_name: fake.company(),
            company_phone: fake.phone_number(),
            company_email: fake.email(),
        })
    }
}
