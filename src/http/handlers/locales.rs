use laravel::prelude::*;

use crate::http::middleware::LOCALES;

pub async fn show(Params(locale): Params<String>, session: Session) -> laravel::Result<Redirect> {
    laravel::abort_unless(LOCALES.contains(&locale.as_str()), 404)?;

    session.put("locale", locale);

    Ok(Redirect::back())
}
