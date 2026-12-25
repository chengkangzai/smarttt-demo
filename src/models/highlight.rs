use laravel::auth::policy;
use laravel::db::Builder;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Action, Area, Tour, User};

#[model]
pub struct Highlight {
    pub id: u64,
    pub tour_id: u64,
    pub place: String,
    pub description: String,
    /// The place in the tour's day-by-day list, from 1. A signed number because the panel keeps the order in one.
    pub order: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    #[belongs_to]
    pub tour: BelongsTo<Tour>,
}

/// Highlights belong to their tour, so the same people keep them.
pub struct HighlightPolicy;

#[policy]
impl HighlightPolicy {
    /// The history of a record is read by those who read the log, whatever they may do with the record.
    pub fn view_activity(user: &User, _record: &Highlight) -> bool {
        user.may(Area::Activity, Action::View)
    }

    pub fn view_any(user: &User) -> bool {
        user.may(Area::Tours, Action::List)
    }

    pub fn view(user: &User, _highlight: &Highlight) -> bool {
        user.may(Area::Tours, Action::View)
    }

    pub fn create(user: &User) -> bool {
        user.may(Area::Tours, Action::Create)
    }

    pub fn update(user: &User, _highlight: &Highlight) -> bool {
        user.may(Area::Tours, Action::Update)
    }

    pub fn delete(user: &User, _highlight: &Highlight) -> bool {
        user.may(Area::Tours, Action::Delete)
    }
}

impl Highlight {
    /// The highlights `user` reaches in the panel. Whoever may not see the hidden tours does not see the
    /// highlights of one, nor a highlight that was deleted.
    pub fn reachable_by(query: Builder<Highlight>, user: Option<&User>) -> Builder<Highlight> {
        let sees_hidden = user.is_some_and(|user| user.may(Area::Tours, Action::SeeHidden));

        query.when(!sees_hidden, |query| {
            query
                .filter(Highlight::deleted_at.is_null())
                .has_where(Highlight::tour, Tour::is_active.eq(true) & Tour::deleted_at.is_null())
        })
    }
}

#[factory(Highlight)]
pub struct HighlightFactory;

impl HighlightFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Highlight> {
        create!(Highlight {
            tour: Tour::factory(),
            place: fake.city(),
            description: fake.paragraph(),
            order: fake.number(1..=10),
        })
    }

    pub fn deleted(self) -> Self {
        self.state(|highlight, _| highlight.deleted_at(laravel::now()))
    }
}
