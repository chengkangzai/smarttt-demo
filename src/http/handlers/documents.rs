//! The invoice of a booking and the receipt of a payment, as PDFs made when they are asked for. Whoever may view the
//! booking may open them. Anyone else, a guest and a customer guessing an id included, gets the same 404 as for a
//! booking that does not exist, and so does a site without `AGENCY_FEATURES`.

use laravel::auth::Auth;
use laravel::http::Download;
use laravel::prelude::*;

use crate::config::Features;
use crate::models::User;
use crate::pdf::{self, Compression, Sheet, sheets};

/// The PDF itself, named, never cached by a shared cache, and shown in the browser rather than saved.
fn pdf_response(sheet: &Sheet) -> laravel::Result<Response> {
    let rendered = pdf::render(sheet, Compression::On)?;
    let name = format!("{}.pdf", sheet.number);

    Ok(Download::new(name.clone(), rendered.bytes)
        .with_headers([
            ("content-type", "application/pdf".to_string()),
            ("content-disposition", format!("inline; filename=\"{name}\"")),
            ("cache-control", "private, no-store".to_string()),
            ("x-content-type-options", "nosniff".to_string()),
        ])
        .into_response())
}

pub async fn invoice(Params(id): Params<u64>, auth: Auth<User>) -> laravel::Result<Response> {
    laravel::abort_unless(Features::agency(), 404)?;
    let user = auth.user().await?;
    let booking = sheets::reachable_booking(user.as_ref(), id).await?.or_abort(404)?;

    pdf_response(&sheets::invoice(&booking).await?)
}

pub async fn receipt(Params(id): Params<u64>, auth: Auth<User>) -> laravel::Result<Response> {
    laravel::abort_unless(Features::agency(), 404)?;
    let user = auth.user().await?;
    let (payment, booking) = sheets::reachable_payment(user.as_ref(), id).await?.or_abort(404)?;

    pdf_response(&sheets::receipt(&payment, &booking).await?)
}
