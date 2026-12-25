use laravel::auth::{Access, policy};
use laravel::db::{Builder, Json};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Action, Area, User};

#[model(table = "feedback")]
pub struct Feedback {
    pub id: u64,
    pub name: Option<String>,
    pub content: String,
    #[default]
    pub images: Json<Vec<String>>,
    #[default]
    pub is_listed: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

impl Feedback {
    /// What an entry's images may be. The public form states the same limits in the attributes of its input,
    /// which take no constants, and the panel's form reads them from here.
    pub const MAX_IMAGES: usize = 5;
    pub const MAX_IMAGE_KILOBYTES: usize = 5120;
    pub const IMAGE_TYPES: [&'static str; 4] = ["image/jpeg", "image/png", "image/webp", "image/gif"];

    /// Approved, non-deleted feedback, newest first.
    pub fn approved() -> Builder<Feedback> {
        Feedback::query()
            .filter(Feedback::is_listed.eq(true) & Feedback::deleted_at.is_null())
            .order_by(Feedback::created_at.desc())
            .order_by(Feedback::id.desc())
    }
}

/// Who reads, approves, deletes and adds feedback comes from the permission table. The text of an entry never
/// changes once it is saved.
pub struct FeedbackPolicy;

#[policy]
impl FeedbackPolicy {
    /// The history of a record is read by those who read the log, whatever they may do with the record.
    pub fn view_activity(user: &User, _record: &Feedback) -> bool {
        user.may(Area::Activity, Action::View)
    }

    pub fn view_any(user: &User) -> bool {
        user.may(Area::Feedback, Action::List)
    }

    pub fn view(user: &User, _feedback: &Feedback) -> bool {
        user.may(Area::Feedback, Action::View)
    }

    pub fn create(user: &User) -> bool {
        user.may(Area::Feedback, Action::Create)
    }

    /// Approving runs as an action with its own rule, so no form may change the text.
    pub fn update(_user: &User, _feedback: &Feedback) -> Access {
        Access::deny("Feedback text can't be edited.")
    }

    pub fn delete(user: &User, _feedback: &Feedback) -> bool {
        user.may(Area::Feedback, Action::Delete)
    }

    pub fn restore(user: &User, _feedback: &Feedback) -> bool {
        user.may(Area::Feedback, Action::Restore)
    }

    pub fn force_delete(_user: &User, _feedback: &Feedback) -> Access {
        Access::deny("Feedback stays in the trash so it can be restored.")
    }
}

#[factory(Feedback)]
pub struct FeedbackFactory;

impl FeedbackFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Feedback> {
        create!(Feedback {
            name: fake.name(),
            content: fake.paragraph(),
            images: Vec::<String>::new(),
        })
    }

    pub fn approved(self) -> Self {
        self.state(|feedback, _| feedback.is_listed(true))
    }

    pub fn deleted(self) -> Self {
        self.state(|feedback, _| feedback.deleted_at(laravel::now()))
    }
}
