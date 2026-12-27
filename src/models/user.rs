use laravel::auth::{Access, Authenticatable, RememberToken, UserProvider, policy};
use laravel::container::singleton;
use laravel::db;
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::config::Features;
use crate::models::{Action, Area, Role};

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub role: Option<Role>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

impl User {
    /// Whether this user may do `action` in `area`. A user opens the panel only with a role, a verified email
    /// address and an account that is not deleted. Without `AGENCY_FEATURES` that role is super admin, and the
    /// Users, Packages and Flights screens do not exist.
    pub fn may(&self, area: Area, action: Action) -> bool {
        let Some(role) = self.role else {
            return false;
        };
        if self.email_verified_at.is_none() || self.deleted_at.is_some() {
            return false;
        }

        if Features::agency() {
            role.may(area, action)
        } else {
            role == Role::SuperAdmin
                && !matches!(
                    area,
                    Area::Users | Area::Packages | Area::Flights | Area::Bookings | Area::Payments | Area::Activity
                )
        }
    }
}

/// Who works with the users comes from the permission table. Without `AGENCY_FEATURES` the screen does not exist,
/// so every address of it is a 404. A manager may not touch a super admin or give the role, and nobody deletes
/// themselves, so that one super admin always remains.
pub struct UserPolicy;

#[policy]
impl UserPolicy {
    /// The history of a record is read by those who read the log, whatever they may do with the record.
    pub fn view_activity(user: &User, _record: &User) -> bool {
        user.may(Area::Activity, Action::View)
    }

    pub fn view_any(user: &User) -> Access {
        screen(user, Action::List)
    }

    pub fn view(user: &User, _target: &User) -> Access {
        screen(user, Action::View)
    }

    pub fn create(user: &User) -> Access {
        demo_keeps_users().unwrap_or_else(|| screen(user, Action::Create))
    }

    pub fn update(user: &User, target: &User) -> Access {
        change(user, Action::Update, target)
    }

    pub fn delete(user: &User, target: &User) -> Access {
        let access = change(user, Action::Delete, target);
        if access.allowed() && user.id == target.id {
            return Access::deny("You can't delete yourself.");
        }

        access
    }

    pub fn restore(user: &User, target: &User) -> Access {
        change(user, Action::Restore, target)
    }

    pub fn force_delete(_user: &User, _target: &User) -> Access {
        Access::deny("Users stay in the trash so they can be restored.")
    }
}

fn screen(user: &User, action: Action) -> Access {
    screen_of(user, Area::Users, action, "users")
}

/// What a policy answers for a screen that exists only with `AGENCY_FEATURES`: a 404 without it, else what the
/// permission table says of the user's role for `area`.
pub fn screen_of(user: &User, area: Area, action: Action, what: &str) -> Access {
    if !Features::agency() {
        Access::deny_as_not_found()
    } else if user.may(area, action) {
        Access::allow()
    } else {
        Access::deny(format!("You may not do this with {what}."))
    }
}

/// The demo's users are listed and viewed but never changed, which the panel's menus also leave out.
fn demo_keeps_users() -> Option<Access> {
    Features::demo().then(|| Access::deny(crate::demo::limits::MESSAGE))
}

fn change(user: &User, action: Action, target: &User) -> Access {
    if let Some(refused) = demo_keeps_users() {
        return refused;
    }

    let access = screen(user, action);
    if !access.allowed() || user.role.is_some_and(|role| role.may_change(target.role)) {
        access
    } else {
        Access::deny("Only a super admin changes a super admin.")
    }
}

/// Finds the users who may sign in, which leaves out the deleted. The session guard asks it for the user of every
/// request, so deleting a user signs them out wherever they are.
#[singleton]
pub struct ActiveUsers;

impl UserProvider for ActiveUsers {
    type User = User;

    async fn find(&self, id: &u64) -> laravel::Result<Option<User>> {
        User::query()
            .filter(User::id.eq(*id) & User::deleted_at.is_null())
            .first()
            .await
    }

    async fn find_for_login(&self, email: &str) -> laravel::Result<Option<User>> {
        User::query()
            .filter(User::email.eq(email) & User::deleted_at.is_null())
            .first()
            .await
    }

    async fn update_password(&self, user: &User, password: &PasswordHash) -> laravel::Result<()> {
        let (id, hash, now) = (user.id, password.as_str(), laravel::now());
        db::query!("UPDATE users SET password = {hash}, updated_at = {now} WHERE id = {id}")
            .update()
            .await?;
        Ok(())
    }

    async fn update_remember_token(&self, user: &User, token: &str) -> laravel::Result<()> {
        let id = user.id;
        db::query!("UPDATE users SET remember_token = {token} WHERE id = {id}")
            .update()
            .await?;
        Ok(())
    }
}

/// Where the panel mails an admin, such as a password reset link.
impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Address::new(&user.email).with_name(&user.name)
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn admin(self) -> Self {
        self.role(Role::SuperAdmin)
    }

    pub fn role(self, role: Role) -> Self {
        self.state(move |user, _| user.role(role))
    }

    pub fn deleted(self) -> Self {
        self.state(|user, _| user.deleted_at(laravel::now()))
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }
}
