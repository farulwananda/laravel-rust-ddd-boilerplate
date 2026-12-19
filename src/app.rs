use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::{HandleCors, SecurityHeaders, TrustHosts};
use laravel::{Application, model};

use crate::modules::auth::domain::User;
use crate::routes;
use crate::shared::api;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing.api(routes::api::routes).health("/up");
        })
        .with_middleware(|middleware, _| {
            middleware.remove::<SecurityHeaders>();
            middleware.remove::<TrustHosts>();
            middleware.remove::<HandleCors>();
            middleware.prepend(api::cors_origin);
            middleware.prepend(api::trusted_host);
            middleware.prepend(api::security_headers);
        })
        .with_errors(|errors, _| {
            errors.respond(api::render_error);
        })
}

pub fn create() -> Application {
    configure().create()
}
