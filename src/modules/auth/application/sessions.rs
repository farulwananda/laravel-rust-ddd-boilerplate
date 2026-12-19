use laravel::auth::Passwords;
use laravel::hash::Password;
use laravel::prelude::*;

use crate::modules::auth::domain::{self, Ability, User};

/// Revokes the access token and the other token of its pair.
pub async fn logout(access_token: &str) -> laravel::Result<()> {
    let token = domain::find_token(access_token, Ability::Access).await?.or_abort(401)?;

    domain::revoke_session(&token).await
}

/// Sets a new password with a reset token from the email and revokes every API token of the user. An invalid or
/// expired token fails with the broker's `InvalidInput`.
pub async fn reset_password(
    passwords: &Passwords<User>,
    email: &str,
    token: &str,
    password: &Password,
) -> laravel::Result<()> {
    let user = passwords.reset(email, token, password).await?;

    domain::revoke_all_tokens(user.id).await
}
