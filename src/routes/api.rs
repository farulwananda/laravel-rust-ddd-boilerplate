//! Mounts every module's channels. API versions live only in these prefixes, not in folders.

use laravel::auth::Authenticate;
use laravel::prelude::*;

use crate::modules::auth::{self, AccessTokens, PERMISSION_ACCESS_BACKOFFICE, require_permission};
use crate::modules::{catalog, order, payment};
use crate::shared::api;

pub fn routes(route: &mut Router) {
    route.prefix("/v1").middleware(api::require_app_key).group(|route| {
        auth::client::routes(route);
        catalog::client::routes(route);
        order::client::routes(route);
        payment::client::routes(route);
    });

    route
        .prefix("/backoffice/v1")
        .middleware((
            api::require_app_key,
            Authenticate::via::<AccessTokens>(),
            require_permission(PERMISSION_ACCESS_BACKOFFICE),
        ))
        .group(|route| {
            auth::backoffice::routes(route);
            catalog::backoffice::routes(route);
            order::backoffice::routes(route);
            payment::backoffice::routes(route);
        });

    // Gateway notifications carry the gateway's own signature instead of the app key.
    route.prefix("/webhooks").group(|route| {
        payment::webhooks::routes(route);
    });
}
