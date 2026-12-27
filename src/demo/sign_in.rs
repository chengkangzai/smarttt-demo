use halogen::activity_log::NewActivity;
use halogen::events::Origin;
use halogen::store::ActivityLogStore;
use laravel::auth::Auth;
use laravel::prelude::*;
use serde_json::json;

use crate::config::Features;
use crate::demo::reset;
use crate::models::{ActivityEntry, Role, User};

/// The buttons of the login page: the role, the word in the address, and the label.
const ROLES: [(Role, &str, &str); 4] = [
    (Role::SuperAdmin, "super_admin", "Super Admin"),
    (Role::Manager, "manager", "Manager"),
    (Role::Staff, "staff", "Staff"),
    (Role::Customer, "customer", "Customer"),
];

/// What the login page and the panel's notice ask: the buttons to show, and when the content was last reset.
pub async fn roles() -> laravel::Result<Json<serde_json::Value>> {
    if !Features::demo() {
        return Err(laravel::abort(404));
    }

    let roles: Vec<_> = ROLES
        .iter()
        .map(|(_, slug, label)| json!({ "role": slug, "label": label }))
        .collect();

    Ok(Json(json!({
        "roles": roles,
        "reset_at": reset::last_reset().await?,
    })))
}

/// The page of the panel that a visitor was sent away from to sign in, as a path, or `None` for any other address: the
/// session remembers the full address of the page, and only an address of the panel itself is returned to.
pub fn panel_path(address: &str) -> Option<String> {
    let path = match address.split_once("://") {
        Some(("http" | "https", rest)) => &rest[rest.find('/')?..],
        Some(_) => return None,
        None => address,
    };
    let panel = path.strip_prefix("/admin")?;
    let in_the_panel = panel.is_empty() || panel.starts_with(['/', '?']);
    let plain = !path.starts_with("//") && !path.contains(['\\', '\n', '\r']) && !path.contains("..");

    (in_the_panel && plain).then(|| path.to_string())
}

/// Signs the visitor in as the demo account of one role. The session id changes, as at any login. A visitor who came
/// from a page of the panel, such as the form to book a departure, goes back to it.
pub async fn store(
    Params(slug): Params<String>,
    auth: Auth<User>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    if !Features::demo() {
        return Err(laravel::abort(404));
    }

    let (role, ..) = ROLES.iter().find(|(_, name, _)| *name == slug).or_abort(404)?;
    let user = User::query()
        .filter(User::role.eq(*role) & User::deleted_at.is_null())
        .first()
        .await?
        .or_abort(404)?;

    let came_from = session
        .pull::<String>("url.intended")
        .and_then(|address| panel_path(&address));
    auth.login(&user).await?;
    log_sign_in(&user).await?;

    let to = came_from.as_deref().unwrap_or("/admin");
    // The login page's buttons ask in JSON and go where they are told; a plain post is redirected.
    if request.wants_json() {
        return Ok(Json(json!({ "redirect": to })).into_response());
    }

    Ok(Redirect::to(to).into_response())
}

/// Writes the entry that Halogen's own login writes. The buttons sign in outside the panel's routes, where its login
/// event is not recorded, so the entry is written here, with the same event name. It leaves out the visitor's IP address,
/// which Halogen's holds: anyone may sign in to the demo as a manager and read the log.
async fn log_sign_in(user: &User) -> laravel::Result<()> {
    ActivityEntry::record(NewActivity {
        user: json!(user.id),
        origin: Origin::Panel,
        panel: "/admin".to_owned(),
        resource: None,
        record_key: None,
        record_title: None,
        event: "logged_in".to_owned(),
        batch: None,
        tenant: None,
        changes: Vec::new(),
        restored_from: None,
    })
    .await
}
