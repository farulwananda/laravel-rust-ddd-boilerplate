use laravel::config::mail::MailerConfig;
use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::{HandleCors, SecurityHeaders, TrustHosts};
use laravel::{Application, model};

use crate::modules::auth::domain::User;
use crate::modules::{catalog, order, payment};
use crate::routes;
use crate::shared::api;
use crate::shared::messaging::Subscriptions;
use crate::shared::smtp2go::{Smtp2goSettings, Smtp2goTransport};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_config(|config, _| {
            config.mail.add_mailer("smtp2go", MailerConfig::custom("smtp2go"));
        })
        .with_services(|app| {
            app.instance(subscriptions());
            app.mail().extend("smtp2go", async |app, _mailer| {
                let api_key = app.config().section::<Smtp2goSettings>().api_key.clone();

                Ok(Smtp2goTransport { api_key })
            });
        })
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

/// Which module handles which message (`shared::messaging`).
fn subscriptions() -> Subscriptions {
    let mut subscriptions = Subscriptions::default();
    catalog::application::subscribe(&mut subscriptions);
    order::application::subscribe(&mut subscriptions);
    payment::application::subscribe(&mut subscriptions);

    subscriptions
}

pub fn create() -> Application {
    configure().create()
}
