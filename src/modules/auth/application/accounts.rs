use laravel::hash::{self, Password};
use laravel::model::{create, update};

use super::{TokenPair, issue_token_pair};
use crate::modules::auth::domain::User;
use crate::modules::auth::google;

/// The email and password match no account.
#[derive(Debug, thiserror::Error)]
#[error("invalid credentials")]
pub struct InvalidCredentials;

/// Creates a customer and signs them in.
pub async fn register(name: &str, email: &str, password: &Password, device_name: &str) -> laravel::Result<TokenPair> {
    let password = hash::make(password).await?;
    let user = create!(User {
        name,
        email: email.to_lowercase(),
        password: Some(password)
    })
    .await?;

    issue_token_pair(user, device_name, None).await
}

/// Signs in the owner of `email` and `password`, or fails with [`InvalidCredentials`]. A Google-only account has no
/// password and cannot sign in this way.
pub async fn login(email: &str, password: &str, device_name: &str) -> laravel::Result<TokenPair> {
    let user = User::first_where(User::email.eq(email.to_lowercase())).await?;
    let Some(user) = user else {
        return Err(InvalidCredentials.into());
    };
    let Some(hashed) = &user.password else {
        return Err(InvalidCredentials.into());
    };
    if !hash::check(password, hashed).await {
        return Err(InvalidCredentials.into());
    }

    issue_token_pair(user, device_name, None).await
}

/// Signs in the owner of a Google access token, creating or linking the account by email.
pub async fn login_with_google(google_access_token: &str, device_name: &str) -> laravel::Result<TokenPair> {
    let profile = google::profile_from_access_token(google_access_token).await?;
    let email = profile.email.to_lowercase();

    let existing = match User::first_where(User::google_id.eq(&profile.id)).await? {
        Some(user) => Some(user),
        None => User::first_where(User::email.eq(&email)).await?,
    };
    let verified_at = laravel::now().timestamp();

    let user = match existing {
        Some(mut user) => {
            let verified_at = user.email_verified_at.unwrap_or(verified_at);
            update!(user {
                google_id: Some(profile.id),
                email_verified_at: Some(verified_at)
            })
            .await?;
            user
        }
        None => {
            create!(User {
                name: profile.name,
                email,
                password: None::<laravel::hash::PasswordHash>,
                google_id: Some(profile.id),
                email_verified_at: Some(verified_at),
            })
            .await?
        }
    };

    issue_token_pair(user, device_name, None).await
}
