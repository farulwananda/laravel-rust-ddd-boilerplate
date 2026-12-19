use laravel::db;
use laravel::prelude::*;
use laravel::time::Timestamp;

use super::AuthSettings;
use crate::modules::auth::domain::{self, Ability, AccessToken, User};

/// What a sign-in returns: a short-lived access token and a long-lived refresh token.
pub struct TokenPair {
    pub user: User,
    pub access_token: String,
    pub access_token_expires_at: Timestamp,
    pub refresh_token: String,
    pub refresh_token_expires_at: Timestamp,
}

/// Issues an access and a refresh token that share a family, so logout can revoke both. Pass the family of a
/// refreshed session to keep it, or `None` for a new sign-in.
pub async fn issue_token_pair(user: User, device_name: &str, family: Option<&str>) -> laravel::Result<TokenPair> {
    let config = laravel::config();
    let settings = config.section::<AuthSettings>();
    let family = family.map_or_else(|| laravel::str::uuid().to_string(), str::to_owned);
    let now = laravel::now().timestamp();
    let access_token_expires_at = now + settings.access_token_minutes.minutes();
    let refresh_token_expires_at = now + settings.refresh_token_minutes.minutes();

    let access_token =
        domain::issue_token(user.id, device_name, Ability::Access, &family, access_token_expires_at).await?;
    let refresh_token = domain::issue_token(
        user.id,
        device_name,
        Ability::Refresh,
        &family,
        refresh_token_expires_at,
    )
    .await?;

    Ok(TokenPair {
        user,
        access_token,
        access_token_expires_at,
        refresh_token,
        refresh_token_expires_at,
    })
}

/// Rotates: ends the refresh token's session (it and its access token) and issues a new pair in the same family. A
/// used refresh token stops working.
pub async fn refresh_token_pair(user: User, refresh_token: AccessToken) -> laravel::Result<TokenPair> {
    db::transaction(async |_| {
        domain::revoke_session(&refresh_token).await?;

        issue_token_pair(user, &refresh_token.name, Some(&refresh_token.family)).await
    })
    .await
}
