//! The Auth module's client channel: registration, sign-in and the signed-in customer.

mod forms;
mod handlers;
mod resources;

use laravel::auth::Authenticate;
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::modules::auth::{AccessTokens, RefreshTokens};

pub fn routes(route: &mut Router) {
    route.prefix("/auth").group(|route| {
        route.middleware(throttle()).group(|route| {
            route.post("/register", handlers::register);
            route.post("/login", handlers::login);
            route.post("/google", handlers::login_with_google);
            route.post("/forgot-password", handlers::forgot_password);
            route.post("/reset-password", handlers::reset_password);
        });

        route
            .post("/refresh", handlers::refresh)
            .middleware((throttle(), Authenticate::via::<RefreshTokens>()));

        route.middleware(Authenticate::via::<AccessTokens>()).group(|route| {
            route.get("/me", handlers::me);
            route.post("/logout", handlers::logout);
        });
    });
}

fn throttle() -> Throttle {
    Throttle::per_minute(10).bucket("auth")
}
