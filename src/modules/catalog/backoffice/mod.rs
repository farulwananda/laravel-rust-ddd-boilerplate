//! The Catalog module's backoffice channel: staff manage categories and products.

mod forms;
mod handlers;
mod resources;

use laravel::prelude::*;

use crate::modules::auth::require_permission;
use crate::modules::catalog::{PERMISSION_MANAGE, PERMISSION_VIEW};

pub fn routes(route: &mut Router) {
    route.middleware(require_permission(PERMISSION_VIEW)).group(|route| {
        route.get("/categories", handlers::list_categories);
        route.get("/categories/{category}", handlers::show_category);
        route.get("/products", handlers::list_products);
        route.get("/products/{product}", handlers::show_product);
    });

    route.middleware(require_permission(PERMISSION_MANAGE)).group(|route| {
        route.post("/categories", handlers::store_category);
        route.put("/categories/{category}", handlers::update_category);
        route.delete("/categories/{category}", handlers::destroy_category);
        route.post("/products", handlers::store_product);
        route.put("/products/{product}", handlers::update_product);
        route.delete("/products/{product}", handlers::destroy_product);
    });
}
