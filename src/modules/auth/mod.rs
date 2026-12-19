//! The Auth module: registration, sign-in (password, Google, access and refresh tokens), password reset, roles and
//! permissions. Its root is what other modules may use: the access-token guard, the permission middleware, the
//! signed-in user's id and customer details.

pub mod application;
pub mod backoffice;
pub mod client;
pub mod console;
pub mod domain;
pub mod google;

use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use domain::{Ability, User};

/// Required for every backoffice route.
pub const PERMISSION_ACCESS_BACKOFFICE: &str = domain::PERMISSION_ACCESS_BACKOFFICE;

/// The context key that holds the signed-in user's id (also read by the activity log).
const USER_ID: &str = "user_id";

/// Signs the request in with an access token (`Authorization: Bearer`); a refresh token is refused. Use it with
/// `Authenticate::via::<AccessTokens>()`.
#[singleton]
pub struct AccessTokens;

impl RequestGuard for AccessTokens {
    type User = User;

    async fn user(&self, request: &mut Request) -> laravel::Result<Option<User>> {
        signed_in(request, Ability::Access).await
    }
}

/// Signs the request in with a refresh token; only `/auth/refresh` uses it.
#[singleton]
pub struct RefreshTokens;

impl RequestGuard for RefreshTokens {
    type User = User;

    async fn user(&self, request: &mut Request) -> laravel::Result<Option<User>> {
        signed_in(request, Ability::Refresh).await
    }
}

async fn signed_in(request: &Request, ability: Ability) -> laravel::Result<Option<User>> {
    let Some(token) = request.bearer_token() else {
        return Ok(None);
    };
    let user = domain::user_from_token(token, ability).await?;
    if let Some(user) = &user {
        laravel::context::add(USER_ID, user.id);
    }

    Ok(user)
}

/// Answers 403 unless one of the signed-in user's roles grants `permission`. List it after the access-token
/// middleware.
#[middleware]
pub async fn require_permission(request: Request, next: Next, permission: &'static str) -> laravel::Result<Response> {
    if !domain::has_permission(user_id(), permission).await? {
        laravel::abort!(403);
    }

    Ok(next.run(request).await)
}

/// The signed-in user's id, or 0 for a guest.
pub fn user_id() -> u64 {
    laravel::context::get::<u64>(USER_ID).unwrap_or_default()
}

/// What other modules may know about a customer.
#[derive(Clone, Debug)]
pub struct Customer {
    pub id: u64,
    pub public_id: laravel::str::Ulid,
    pub name: String,
    pub email: String,
}

/// The customer with `id`.
pub async fn find_customer(id: u64) -> laravel::Result<Customer> {
    let user = User::find_or_fail(id).await?;

    Ok(Customer {
        id: user.id,
        public_id: user.public_id,
        name: user.name,
        email: user.email,
    })
}
