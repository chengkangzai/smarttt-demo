use std::path::Path;

use laravel::cache;
use laravel::http::{Next, Request, Response, middleware};
use laravel::prelude::*;

use crate::config::Features;
use crate::demo::reset;

/// The first page view 30 days or more after the last reset puts the sample content back. There is no timer, so the
/// site can sleep. Of many visitors who arrive together, one runs the reset; the others find the lock taken and carry
/// on at once. A reset that fails is logged, and the page loads all the same.
#[middleware]
pub async fn reset_when_due(request: Request, next: Next) -> laravel::Result<Response> {
    if Features::demo()
        && let Err(error) = reset_if_due().await
    {
        tracing::error!(%error, "The automatic demo reset failed");
    }

    Ok(next.run(request).await)
}

async fn reset_if_due() -> laravel::Result<()> {
    if !reset::is_due().await? {
        return Ok(());
    }

    // A visitor who waited for the lock may find the reset done, so it asks again once it holds the lock.
    cache::lock("demo-reset", 5.minutes())?
        .get(async || {
            if reset::is_due().await? {
                reset::run(Path::new(reset::CONTENT_DIR)).await?;
            }

            Ok(())
        })
        .await?;

    Ok(())
}
