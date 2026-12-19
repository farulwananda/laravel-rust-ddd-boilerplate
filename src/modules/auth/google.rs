//! Reads the Google account behind an access token that the frontend got from Google Sign-In.

use laravel::http::client;
use serde::Deserialize;

/// Google's OpenID userinfo endpoint.
const USER_INFO_URL: &str = "https://www.googleapis.com/oauth2/v3/userinfo";

#[derive(Debug, thiserror::Error)]
pub enum GoogleError {
    /// Google refused the token: it is wrong or expired.
    #[error("google: the access token is invalid or expired")]
    InvalidToken,
    /// The Google account has no email address.
    #[error("google: the account has no email address")]
    EmailMissing,
}

/// The Google account of a token.
pub struct Profile {
    pub id: String,
    pub email: String,
    pub name: String,
}

#[derive(Deserialize)]
struct Claims {
    #[serde(default)]
    sub: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    name: String,
}

/// Asks Google's userinfo endpoint who owns `access_token`. Google answering 4xx means the token is bad
/// ([`GoogleError::InvalidToken`]); a timeout or 5xx is an outage and returns as the client's error.
pub async fn profile_from_access_token(access_token: &str) -> laravel::Result<Profile> {
    let response = client::get(USER_INFO_URL).token(access_token).accept_json().await?;
    if response.status().is_client_error() {
        return Err(GoogleError::InvalidToken.into());
    }
    if !response.successful() {
        return Err(laravel::Error::msg(format!(
            "google userinfo answered {}",
            response.status()
        )));
    }

    let claims: Claims = response.json()?;
    if claims.sub.is_empty() {
        return Err(GoogleError::InvalidToken.into());
    }
    if claims.email.is_empty() {
        return Err(GoogleError::EmailMissing.into());
    }
    let name = if claims.name.is_empty() {
        claims.email.clone()
    } else {
        claims.name
    };

    Ok(Profile {
        id: claims.sub,
        email: claims.email,
        name,
    })
}
