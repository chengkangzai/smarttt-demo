use laravel::http::middleware::{LimitUploads, Throttle};
use laravel::prelude::*;

use crate::demo::sign_in;
use crate::http::handlers::{documents, feedback, home, locales, tours};

pub fn routes(route: &mut Router) {
    route.get("/", home::show);
    route
        .post("/feedback", feedback::store)
        // Five images of 5 MB and the text. Laravel's own limit is 16 MB for the whole form.
        .middleware(LimitUploads::megabytes(26))
        .middleware(Throttle::per_minute(5));
    route.get("/locale/{locale}", locales::show);
    route.get("/tours/search", tours::index);
    route.get("/tours/{slug}", tours::show);
    route.get("/bookings/{id}/invoice.pdf", documents::invoice);
    route.get("/payments/{id}/receipt.pdf", documents::receipt);

    route.get("/demo/roles", sign_in::roles);
    route
        .post("/demo/sign-in/{role}", sign_in::store)
        .middleware(Throttle::per_minute(10));

    route.fallback(async || laravel::abort(404));
}
