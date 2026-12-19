use laravel::str::Ulid;
use serde::Serialize;

use crate::modules::auth::application::TokenPair;
use crate::modules::auth::domain::User;
use crate::shared::api;

#[derive(Serialize)]
pub struct UserResource {
    id: Ulid,
    name: String,
    email: String,
    email_verified_at: Option<String>,
    has_password: bool,
    created_at: String,
}

impl From<&User> for UserResource {
    fn from(user: &User) -> Self {
        Self {
            id: user.public_id,
            name: user.name.clone(),
            email: user.email.clone(),
            email_verified_at: user.email_verified_at.map(api::time),
            has_password: user.password.is_some(),
            created_at: api::time(user.created_at),
        }
    }
}

#[derive(Serialize)]
pub struct TokenPairResource {
    token_type: &'static str,
    access_token: String,
    access_token_expires_at: String,
    expires_in: i64,
    refresh_token: String,
    refresh_token_expires_at: String,
    user: UserResource,
}

impl From<TokenPair> for TokenPairResource {
    fn from(pair: TokenPair) -> Self {
        Self {
            token_type: "Bearer",
            expires_in: pair.access_token_expires_at.as_second() - laravel::now().timestamp().as_second(),
            access_token_expires_at: api::time(pair.access_token_expires_at),
            refresh_token_expires_at: api::time(pair.refresh_token_expires_at),
            user: UserResource::from(&pair.user),
            access_token: pair.access_token,
            refresh_token: pair.refresh_token,
        }
    }
}
