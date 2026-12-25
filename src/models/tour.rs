use laravel::auth::{Access, policy};
use laravel::db::{Builder, Json};
use laravel::model::{Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Action, Area, Highlight, User};

#[model]
pub struct Tour {
    pub id: u64,
    pub tour_code: String,
    pub name: String,
    pub slug: String,
    pub category: String,
    pub days: u32,
    pub nights: u32,
    #[default]
    pub is_active: bool,
    pub thumbnail_path: Option<String>,
    pub itinerary_path: Option<String>,
    pub countries: Json<Vec<String>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    #[has_many]
    pub highlights: HasMany<Highlight>,
    /// The highlights an admin sees and edits, which leave out the ones deleted before.
    #[has_many(filter = Highlight::deleted_at.is_null())]
    pub live_highlights: HasMany<Highlight>,
}

impl Tour {
    /// Tours visitors may see: active and not deleted, in id order.
    pub fn public() -> Builder<Tour> {
        Tour::query()
            .filter(Tour::is_active.eq(true) & Tour::deleted_at.is_null())
            .order_by(Tour::id)
    }

    /// Whether visitors see the tour: it is active and not deleted.
    pub fn is_visible(&self) -> bool {
        self.is_active && self.deleted_at.is_none()
    }

    /// The tours `user` reaches in the panel. Whoever may not see the hidden ones sees what visitors see, however
    /// they ask: by list, search, filter or address.
    pub fn reachable_by(query: Builder<Tour>, user: Option<&User>) -> Builder<Tour> {
        let sees_hidden = user.is_some_and(|user| user.may(Area::Tours, Action::SeeHidden));

        query.when(!sees_hidden, |query| {
            query.filter(Tour::is_active.eq(true) & Tour::deleted_at.is_null())
        })
    }

    /// The tour's highlights that have not been deleted, in display order.
    pub fn visible_highlights(&self) -> Builder<Highlight> {
        self.highlights()
            .filter(Highlight::deleted_at.is_null())
            .order_by(Highlight::order)
            .order_by(Highlight::id)
    }
}

/// Who may do what with the tours comes from the permission table. Tours are only moved to the trash.
pub struct TourPolicy;

#[policy]
impl TourPolicy {
    /// The history of a record is read by those who read the log, whatever they may do with the record.
    pub fn view_activity(user: &User, _record: &Tour) -> bool {
        user.may(Area::Activity, Action::View)
    }

    pub fn view_any(user: &User) -> bool {
        user.may(Area::Tours, Action::List)
    }

    pub fn view(user: &User, tour: &Tour) -> bool {
        user.may(Area::Tours, Action::View) && (tour.is_visible() || user.may(Area::Tours, Action::SeeHidden))
    }

    pub fn create(user: &User) -> bool {
        user.may(Area::Tours, Action::Create)
    }

    pub fn update(user: &User, _tour: &Tour) -> bool {
        user.may(Area::Tours, Action::Update)
    }

    pub fn delete(user: &User, _tour: &Tour) -> bool {
        user.may(Area::Tours, Action::Delete)
    }

    pub fn restore(user: &User, _tour: &Tour) -> bool {
        user.may(Area::Tours, Action::Restore)
    }

    pub fn force_delete(_user: &User, _tour: &Tour) -> Access {
        Access::deny("Tours stay in the trash so they can be restored.")
    }
}

#[factory(Tour)]
pub struct TourFactory;

impl TourFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Tour> {
        let days = fake.number(1..=7);

        create!(Tour {
            tour_code: fake.alphanumeric(8),
            name: fake.sentence(),
            slug: fake.unique().slug(),
            category: *fake.pick(&["Asia", "Exotic", "Europe"]),
            days,
            nights: days - 1,
            countries: vec![fake.country()],
        })
    }

    pub fn inactive(self) -> Self {
        self.state(|tour, _| tour.is_active(false))
    }

    pub fn deleted(self) -> Self {
        self.state(|tour, _| tour.deleted_at(laravel::now()))
    }
}
