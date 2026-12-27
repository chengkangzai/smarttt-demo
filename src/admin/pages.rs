use halogen::form::{Form, Section, Select, TagsInput, TextInput, Textarea, Toggle};
use halogen::{ActionResult, Input};
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::validation::{Field, InvalidInput, Rule, RuleError, ValidationRule};
use serde::{Deserialize, Serialize};

use crate::config::Features;
use crate::models::money::input as money;
use crate::models::{Setting, SettingsPolicy, Tour, User};
use crate::policies::AdminPolicy;

const LANGUAGES: [(&str, &str); 3] = [("en", "English"), ("ms", "Malay"), ("zh", "Chinese")];

/// What the settings page edits: the one row of the `settings` table that the public site reads.
#[derive(Input, Serialize, Deserialize)]
pub struct SiteSettings {
    pub site_name: String,
    pub company_phone: String,
    pub company_email: String,
    pub company_address: Option<String>,
    pub default_language: String,
    pub multi_language_enable: bool,
    pub facebook_enable: bool,
    pub facebook_link: Option<String>,
    pub instagram_enable: bool,
    pub instagram_link: Option<String>,
    pub whatsapp_enable: bool,
    pub whatsapp_link: Option<String>,
    pub twitter_enable: bool,
    pub twitter_link: Option<String>,
    pub tour_categories: Vec<String>,
    pub default_tour_days: u32,
    pub default_tour_nights: u32,
    pub default_tour_active: bool,
    /// What a deposit costs for each guest, in sen: asked for on the agency site alone, and `None` on Ashween's.
    #[serde(default)]
    pub deposit_per_guest_sen: Option<u32>,
}

/// Whether the site has the agency's features, which the settings that belong to them ask.
fn agency_only(_user: &User) -> bool {
    Features::agency()
}

/// A category that tours still use, even deleted ones, stays in the list.
struct KeepsUsedCategories;

impl ValidationRule for KeepsUsedCategories {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let submitted: Vec<&str> = field
            .value
            .and_then(|value| value.as_array())
            .map(|names| names.iter().filter_map(|name| name.as_str()).map(str::trim).collect())
            .unwrap_or_default();

        for name in Setting::current().await?.tour_categories.0 {
            if !submitted.contains(&name.as_str())
                && Tour::query().filter(Tour::category.eq(name.as_str())).exists().await?
            {
                return Err(RuleError::invalid(format!(
                    "Tours still use the category {name}, so it can't be removed."
                )));
            }
        }

        Ok(())
    }
}

#[halogen::page(slug = "settings", title = "Site settings", policy = SettingsPolicy::update)]
impl halogen::Page for SettingsPage {
    fn components(form: Form<SiteSettings>) -> Form<SiteSettings> {
        // A social link is optional, and when given it is an `https` address, since it ends up in a visitor's browser.
        let https = || Rule::url(["https"]);

        form.components((
            Section::new("Company").columns(2).schema((
                TextInput::new(SiteSettings::site_name).required().max_length(255),
                TextInput::new(SiteSettings::company_phone).required().max_length(255),
                TextInput::new(SiteSettings::company_email)
                    .email()
                    .required()
                    .max_length(255),
                Textarea::new(SiteSettings::company_address).max_length(255),
                TextInput::new(SiteSettings::deposit_per_guest_sen)
                    .label("Deposit per guest")
                    .prefix("RM")
                    .format_state_with(money::to_ringgit)
                    .dehydrate_state_with(money::to_sen)
                    .rule(Rule::custom(money::IsAPrice))
                    .visible_for(agency_only),
            )),
            Section::new("Language").columns(2).schema((
                Select::new(SiteSettings::default_language)
                    .options(LANGUAGES)
                    .required(),
                Toggle::new(SiteSettings::multi_language_enable).label("Show the language menu"),
            )),
            Section::new("Tours").columns(2).schema((
                TagsInput::new(SiteSettings::tour_categories)
                    .label("Categories")
                    .helper_text("The categories the tour form offers, in this order.")
                    .required()
                    .min_items(1)
                    .max_items(100)
                    .tag_rules([Rule::required(), Rule::max_length(255)])
                    .rule(Rule::distinct())
                    .rule(Rule::custom(KeepsUsedCategories))
                    .column_span_full(),
                TextInput::new(SiteSettings::default_tour_days)
                    .label("Days of a new tour")
                    .required()
                    .min_value(0),
                TextInput::new(SiteSettings::default_tour_nights)
                    .label("Nights of a new tour")
                    .required()
                    .min_value(0),
                Toggle::new(SiteSettings::default_tour_active).label("A new tour is active"),
            )),
            Section::new("Social links").columns(2).schema((
                Toggle::new(SiteSettings::facebook_enable).label("Facebook"),
                TextInput::new(SiteSettings::facebook_link)
                    .label("Facebook link")
                    .max_length(255)
                    .rule(https()),
                Toggle::new(SiteSettings::instagram_enable).label("Instagram"),
                TextInput::new(SiteSettings::instagram_link)
                    .label("Instagram link")
                    .max_length(255)
                    .rule(https()),
                Toggle::new(SiteSettings::whatsapp_enable).label("WhatsApp"),
                TextInput::new(SiteSettings::whatsapp_link)
                    .label("WhatsApp link")
                    .max_length(255)
                    .rule(https()),
                Toggle::new(SiteSettings::twitter_enable).label("Twitter"),
                TextInput::new(SiteSettings::twitter_link)
                    .label("Twitter link")
                    .max_length(255)
                    .rule(https()),
            )),
        ))
    }

    async fn mount(_user: &User) -> laravel::Result<Option<SiteSettings>> {
        let row = Setting::current().await?;
        let link = |link: String| Some(link).filter(|link| !link.is_empty());

        Ok(Some(SiteSettings {
            site_name: row.site_name,
            company_phone: row.company_phone,
            company_email: row.company_email,
            company_address: row.company_address,
            default_language: row.default_language,
            multi_language_enable: row.multi_language_enable,
            facebook_enable: row.facebook_enable,
            facebook_link: link(row.facebook_link),
            instagram_enable: row.instagram_enable,
            instagram_link: link(row.instagram_link),
            whatsapp_enable: row.whatsapp_enable,
            whatsapp_link: link(row.whatsapp_link),
            twitter_enable: row.twitter_enable,
            twitter_link: link(row.twitter_link),
            tour_categories: row.tour_categories.0,
            default_tour_days: row.default_tour_days,
            default_tour_nights: row.default_tour_nights,
            default_tour_active: row.default_tour_active,
            deposit_per_guest_sen: Features::agency().then_some(row.deposit_per_guest_sen),
        }))
    }

    async fn submit(_user: &User, input: SiteSettings) -> laravel::Result<ActionResult> {
        let existing = Setting::query().order_by(Setting::id).first().await?;
        // Only the agency site asks for it. Elsewhere the column keeps what it holds.
        let deposit = |current: u32| match Features::agency() {
            true => input.deposit_per_guest_sen.unwrap_or(current),
            false => current,
        };

        if Features::demo() {
            let current = Setting::current().await?;
            let link = |link: &Option<String>| link.clone().unwrap_or_default();
            let unchanged = input.site_name == current.site_name
                && input.company_phone == current.company_phone
                && input.company_email == current.company_email
                && input.company_address == current.company_address
                && input.facebook_enable == current.facebook_enable
                && link(&input.facebook_link) == current.facebook_link
                && input.instagram_enable == current.instagram_enable
                && link(&input.instagram_link) == current.instagram_link
                && input.whatsapp_enable == current.whatsapp_enable
                && link(&input.whatsapp_link) == current.whatsapp_link
                && input.twitter_enable == current.twitter_enable
                && link(&input.twitter_link) == current.twitter_link;
            if !unchanged {
                let mut errors = InvalidInput::new();
                errors.add(
                    "site_name",
                    "The demo keeps the site name, contact details and social links as they are.",
                );
                return Err(errors.into());
            }
        }

        match existing {
            Some(mut row) => {
                update!(row {
                    site_name: input.site_name,
                    company_phone: input.company_phone,
                    company_email: input.company_email,
                    company_address: input.company_address,
                    default_language: input.default_language,
                    multi_language_enable: input.multi_language_enable,
                    facebook_enable: input.facebook_enable,
                    facebook_link: input.facebook_link.unwrap_or_default(),
                    instagram_enable: input.instagram_enable,
                    instagram_link: input.instagram_link.unwrap_or_default(),
                    whatsapp_enable: input.whatsapp_enable,
                    whatsapp_link: input.whatsapp_link.unwrap_or_default(),
                    twitter_enable: input.twitter_enable,
                    twitter_link: input.twitter_link.unwrap_or_default(),
                    tour_categories: Json(input.tour_categories),
                    default_tour_days: input.default_tour_days,
                    default_tour_nights: input.default_tour_nights,
                    default_tour_active: input.default_tour_active,
                    deposit_per_guest_sen: deposit(row.deposit_per_guest_sen),
                })
                .await?;
            }
            None => {
                create!(Setting {
                    site_name: input.site_name,
                    company_phone: input.company_phone,
                    company_email: input.company_email,
                    company_address: input.company_address,
                    default_language: input.default_language,
                    multi_language_enable: input.multi_language_enable,
                    facebook_enable: input.facebook_enable,
                    facebook_link: input.facebook_link.unwrap_or_default(),
                    instagram_enable: input.instagram_enable,
                    instagram_link: input.instagram_link.unwrap_or_default(),
                    whatsapp_enable: input.whatsapp_enable,
                    whatsapp_link: input.whatsapp_link.unwrap_or_default(),
                    twitter_enable: input.twitter_enable,
                    twitter_link: input.twitter_link.unwrap_or_default(),
                    tour_categories: Json(input.tour_categories),
                    default_tour_days: input.default_tour_days,
                    default_tour_nights: input.default_tour_nights,
                    default_tour_active: input.default_tour_active,
                    deposit_per_guest_sen: deposit(20_000),
                })
                .await?;
            }
        }

        Ok(ActionResult::success("Settings saved."))
    }
}

/// What the profile edits: the signed-in admin's name. The email stays fixed.
#[derive(Input, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
}

#[halogen::page(slug = "profile", title = "Profile", policy = AdminPolicy::edit_profile)]
impl halogen::Page for ProfilePage {
    fn components(form: Form<Profile>) -> Form<Profile> {
        form.components((TextInput::new(Profile::name).required().max_length(255),))
    }

    async fn mount(user: &User) -> laravel::Result<Option<Profile>> {
        Ok(Some(Profile {
            name: user.name.clone(),
        }))
    }

    async fn submit(user: &User, profile: Profile) -> laravel::Result<ActionResult> {
        user.clone().update().name(profile.name).await?;
        Ok(ActionResult::success("Profile saved."))
    }
}
