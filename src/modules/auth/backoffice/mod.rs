//! The Auth module's backoffice channel: staff, users and roles.

mod handlers;
mod resources;

use laravel::prelude::*;

use crate::modules::auth::domain::{PERMISSION_MANAGE_USERS, PERMISSION_VIEW_USERS};
use crate::modules::auth::require_permission;

pub fn routes(route: &mut Router) {
    route.get("/me", handlers::me);

    route
        .middleware(require_permission(PERMISSION_VIEW_USERS))
        .group(|route| {
            route.get("/roles", handlers::list_roles);
            route.get("/users", handlers::list_users);
            route.get("/users/{user}", handlers::show_user);
        });

    route
        .put("/users/{user}/roles", handlers::update_user_roles)
        .middleware(require_permission(PERMISSION_MANAGE_USERS));
}
