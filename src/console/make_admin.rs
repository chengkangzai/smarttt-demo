use laravel::config::Section;
use laravel::console::{Console, command};
use laravel::model::{create, update};

use crate::models::{Role, User};

const MINIMUM_PASSWORD_LENGTH: usize = 12;

/// Where `user:make-admin` finds the password before it asks for one.
#[derive(Clone, Section)]
pub struct AdminAccount {
    #[env("ADMIN_PASSWORD")]
    pub password: Option<String>,
}

/// Create a verified admin, or make an existing user a verified admin.
#[command("user:make-admin")]
pub async fn make_admin(
    /// The admin's name.
    #[arg(long)]
    name: String,
    /// The email address the admin signs in with.
    #[arg(long)]
    email: String,
    account: Section<AdminAccount>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let existing = User::query().filter(User::email.eq(email.as_str())).first().await?;

    if let Some(mut user) = existing {
        if user.deleted_at.is_some() {
            console.error(format!(
                "{email} belongs to a deleted user, who can't sign in. Restore them first."
            ));
            return Ok(1);
        }

        let verified_at = user.email_verified_at.unwrap_or_else(|| laravel::now().into());
        update!(user {
            role: Role::SuperAdmin,
            email_verified_at: verified_at
        })
        .await?;
        console.success(format!("{email} is now a verified admin. Their password is unchanged."));
        return Ok(0);
    }

    // Never taken from an argument, which would end up in the shell history and the process list.
    let password = match account.password.clone() {
        Some(password) => password,
        None => console.password("Password").required(true).await?,
    };
    if password.chars().count() < MINIMUM_PASSWORD_LENGTH {
        console.error(format!(
            "The password must be at least {MINIMUM_PASSWORD_LENGTH} characters."
        ));
        return Ok(1);
    }

    create!(User {
        name: &name,
        email: &email,
        password: &password,
        email_verified_at: laravel::now(),
        role: Role::SuperAdmin,
    })
    .await?;
    console.success(format!("Created the admin {email}."));
    Ok(0)
}
