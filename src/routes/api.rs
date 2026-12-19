//! Mounts every module's channels. API versions live only in these prefixes, not in folders.

use laravel::prelude::*;

use crate::shared::api;

pub fn routes(route: &mut Router) {
    route.prefix("/v1").middleware(api::require_app_key).group(|_route| {});
}
