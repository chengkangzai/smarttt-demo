use halogen::action::{
    ActionGroup, Actions, BulkActions, DeleteAction, DeleteBulkAction, EditAction, RestoreAction, RestoreBulkAction,
    ViewAction,
};
use halogen::entries::{Infolist, TextEntry};
use halogen::form::{Form, Hidden, Operation, Rule, Rules, Select, TextInput};
use halogen::table::{SelectFilter, Table, TextColumn, TrashedFilter};
use halogen::{HasOptions, Icon};
use laravel::time::Timestamp;

use crate::models::{Role, User, UserPolicy};

/// The roles the filter offers, in the order of the spec.
const ROLES: [(&str, &str); 4] = [
    ("super_admin", "Super Admin"),
    ("manager", "Manager"),
    ("staff", "Staff"),
    ("customer", "Customer"),
];

/// The people who sign in to the panel, kept by the admins their role allows.
#[halogen::resource(
    model = User,
    policy = UserPolicy,
    navigation_icon = Icon::Users,
    record_title_attribute = User::name,
    globally_searchable_attributes = [User::name, User::email],
    soft_deletes = User::deleted_at
)]
impl halogen::ResourceHooks for UserResource {
    fn form(form: Form<User>) -> Form<User> {
        form.components((
            TextInput::new(User::name).required().max_length(255),
            TextInput::new(User::email).email().required().max_length(255).unique(),
            Select::new(User::role).enum_options().required(),
            TextInput::new(User::password)
                .password()
                .revealable()
                .required_on(Operation::Create)
                .min_length(8),
            // A user made here is verified, since an admin vouches for the address.
            Hidden::fill_on_create(User::email_verified_at, |_: &User| Timestamp::from(laravel::now())),
        ))
    }

    /// Nobody changes their own role, and only a super admin gives the super admin role, so that a manager can't
    /// make a super admin of anyone, themselves included. The save is refused with a message on the field.
    fn rules(user: &User, record: Option<&User>) -> Rules<User> {
        let own = record.filter(|record| record.id == user.id);

        match (own, user.role) {
            (Some(own), _) => Rules::new().field(User::role, [Rule::one_of([own.role])]),
            (None, Some(role)) if !role.may_give(Role::SuperAdmin) => {
                Rules::new().field(User::role, [Rule::not_one_of([Role::SuperAdmin])])
            }
            _ => Rules::new(),
        }
    }

    fn infolist(infolist: Infolist<User>) -> Infolist<User> {
        infolist.components((
            TextEntry::new(User::name),
            TextEntry::new(User::email),
            TextEntry::new(User::role)
                .badge()
                .labels(Role::options())
                .placeholder("No role"),
            TextEntry::new(User::email_verified_at)
                .label("Verified")
                .date_time()
                .placeholder("Not verified"),
            TextEntry::new(User::created_at).label("Created").date_time(),
            TextEntry::new(User::deleted_at)
                .label("Deleted")
                .date_time()
                .placeholder("Not deleted"),
        ))
    }

    fn table(table: Table<User>) -> Table<User> {
        table
            .columns((
                TextColumn::new(User::name).searchable(),
                TextColumn::new(User::email).searchable().sortable(),
                TextColumn::new(User::role)
                    .badge()
                    .labels(Role::options())
                    .placeholder("No role")
                    .sortable(),
            ))
            .filters((
                SelectFilter::new(User::role).options_with(|_: User| async {
                    Ok(ROLES
                        .map(|(value, label)| (value.to_owned(), label.to_owned()))
                        .to_vec())
                }),
                TrashedFilter::new().label("Deleted users"),
            ))
    }

    fn record_actions(actions: Actions<Self>) -> Actions<Self> {
        actions.group(
            ActionGroup::new()
                .add::<ViewAction>()
                .add::<EditAction>()
                .add::<DeleteAction>()
                .add::<RestoreAction>(),
        )
    }

    fn toolbar_actions(actions: BulkActions<Self>) -> BulkActions<Self> {
        actions.add::<DeleteBulkAction>().add::<RestoreBulkAction>()
    }
}
