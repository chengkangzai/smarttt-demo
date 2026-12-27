use std::str::FromStr;

use halogen::csp::Directive;
use halogen::{Panel, Plugin, schema};
use laravel::config::Section;
use serde::Deserialize;

use crate::models::User;

/// Tour photos and feedback images live on the `public` disk. In production that is a bucket on
/// another host, so the panel's content security policy must allow that host for its previews.
/// The host is the disk's public URL, which Laravel Cloud puts in `LARAVEL_CLOUD_DISK_CONFIG`.
#[derive(Clone, Section)]
pub struct PublicImages {
    #[env("LARAVEL_CLOUD_DISK_CONFIG")]
    buckets: Option<CloudBuckets>,
}

impl PublicImages {
    /// The scheme and host that the `public` disk's files are served from, if it is a bucket.
    fn origin(&self) -> Option<String> {
        let url = self
            .buckets
            .as_ref()?
            .0
            .iter()
            .find(|bucket| bucket.disk == "public")?
            .url
            .as_deref()?;
        let (scheme, rest) = url.split_once("://")?;
        let host = rest.split('/').next().filter(|host| !host.is_empty())?;

        Some(format!("{scheme}://{host}"))
    }
}

#[derive(Clone, Debug, Default)]
struct CloudBuckets(Vec<CloudBucket>);

#[derive(Clone, Debug, Deserialize)]
struct CloudBucket {
    disk: String,
    url: Option<String>,
}

impl FromStr for CloudBuckets {
    type Err = serde_json::Error;

    fn from_str(json: &str) -> Result<Self, Self::Err> {
        serde_json::from_str(json).map(Self)
    }
}

#[derive(Default)]
pub struct PublicImagesPlugin;

impl Plugin<User> for PublicImagesPlugin {
    const ID: &'static str = "public-images";
    const SCHEMA: u32 = schema::VERSION;
    type Config = PublicImages;

    fn register(&self, panel: Panel<User>, config: &PublicImages) -> Panel<User> {
        match config.origin() {
            Some(origin) => panel.content_security_policy(Directive::ImgSrc, [origin]),
            None => panel,
        }
    }
}
