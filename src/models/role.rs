use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};

/// What a user does in the panel. A user has at most one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum, halogen::HasLabel, halogen::HasOptions)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    SuperAdmin,
    Manager,
    Staff,
    Customer,
}

/// A part of the panel with its own row in the permission table. Highlights belong to the tours, and the prices and
/// the flight list of a package belong to the packages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Dashboard,
    Profile,
    Tours,
    Packages,
    Flights,
    Feedback,
    Settings,
    Users,
    Bookings,
    Payments,
    /// The history of changes: a page, and a timeline on each record. It is only ever read.
    Activity,
}

/// Something a user may do in an area. For bookings and payments, `SeeHidden` is seeing those of every customer, and
/// the deleted ones; a customer sees their own alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    List,
    View,
    Create,
    Update,
    Delete,
    Restore,
    /// Lists feedback on the site and takes it off again.
    Approve,
    /// Sees what visitors don't: the inactive and the deleted tours, and the packages that are not open.
    SeeHidden,
}

impl Role {
    /// The permission table of SPEC.md, "Users and roles", and the only place that holds it. Every policy, page,
    /// action and widget of the panel asks it by way of [`User::may`](crate::models::User::may).
    ///
    /// It answers for a role alone. What depends on the record, such as a manager and a super admin, is answered by
    /// [`may_change`](Self::may_change) and [`may_give`](Self::may_give).
    pub fn may(self, area: Area, action: Action) -> bool {
        use Action::*;
        use Area::*;

        match (self, area, action) {
            // A payment is never edited, and can't come back once it is deleted.
            (_, Payments, Update | Restore | SeeHidden | Approve) => false,
            // Only these two read the log, and nobody writes to it by hand.
            (Self::SuperAdmin | Self::Manager, Activity, action) => action == View,
            (_, Activity, _) => false,
            (Self::SuperAdmin | Self::Manager, ..) => true,
            (_, Dashboard | Profile, _) => true,
            (Self::Staff, Tours | Packages | Flights, _) => true,
            (Self::Staff, Bookings, action) => !matches!(action, Delete | Restore),
            (Self::Staff, Payments, List | View | Create) => true,
            (Self::Customer, Bookings, List | View | Create) => true,
            (Self::Customer, Payments, View) => true,
            (Self::Staff, Feedback, action) => action != Approve,
            (Self::Staff, Users, List | View) => true,
            (Self::Customer, Tours | Packages, List | View) => true,
            _ => false,
        }
    }

    /// Whether this role may change, delete or restore a user whose role is `target`: only a super admin touches a
    /// super admin.
    pub fn may_change(self, target: Option<Role>) -> bool {
        target != Some(Role::SuperAdmin) || self == Role::SuperAdmin
    }

    /// Whether this role may give `role` to anyone, itself included: only a super admin makes a super admin.
    pub fn may_give(self, role: Role) -> bool {
        role != Role::SuperAdmin || self == Role::SuperAdmin
    }
}
