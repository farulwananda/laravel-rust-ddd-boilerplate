use laravel::db::{self, col};
use laravel::model::{create, model};
use laravel::prelude::*;
use laravel::time::{Span, Timestamp};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::User;

/// What a token may be used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Ability {
    /// Calls the API. Short-lived.
    Access,
    /// Only exchanges itself for a new token pair. Long-lived, single use.
    Refresh,
}

/// One bearer token of a user. Only its SHA-256 hash is stored, so a leaked database leaks no working token. The
/// access and refresh token of one sign-in share a family, so logout can revoke both.
#[model]
pub struct AccessToken {
    pub id: u64,
    pub user_id: u64,
    pub name: String,
    pub ability: Ability,
    #[serde(skip)]
    pub token_hash: String,
    pub family: String,
    pub expires_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Creates a token and returns its plain text, which is shown once and never stored.
pub async fn issue_token(
    user_id: u64,
    name: &str,
    ability: Ability,
    family: &str,
    expires_at: Timestamp,
) -> laravel::Result<String> {
    let plain = laravel::str::random(64);
    create!(AccessToken {
        user_id,
        name,
        ability,
        token_hash: hash_token(&plain),
        family,
        expires_at
    })
    .await?;

    Ok(plain)
}

/// The unexpired token of `ability` whose plain text is `plain`.
pub async fn find_token(plain: &str, ability: Ability) -> laravel::Result<Option<AccessToken>> {
    AccessToken::query()
        .filter(AccessToken::token_hash.eq(hash_token(plain)))
        .filter(AccessToken::ability.eq(ability))
        .filter(AccessToken::expires_at.gt(laravel::now().timestamp()))
        .first()
        .await
}

/// The user of a bearer token of `ability`; `None` when the token is unknown or expired.
pub async fn user_from_token(plain: &str, ability: Ability) -> laravel::Result<Option<User>> {
    match find_token(plain, ability).await? {
        Some(token) => User::find(token.user_id).await,
        None => Ok(None),
    }
}

/// Deletes `token` and the other token of its pair.
pub async fn revoke_session(token: &AccessToken) -> laravel::Result<()> {
    AccessToken::query()
        .filter(AccessToken::user_id.eq(token.user_id))
        .filter(AccessToken::id.eq(token.id) | AccessToken::family.eq(&token.family))
        .delete()
        .await?;

    Ok(())
}

/// Signs the user out everywhere.
pub async fn revoke_all_tokens(user_id: u64) -> laravel::Result<()> {
    AccessToken::query()
        .filter(AccessToken::user_id.eq(user_id))
        .delete()
        .await?;

    Ok(())
}

/// Deletes tokens that expired more than `keep` ago.
pub async fn prune_expired_tokens(keep: Span) -> laravel::Result<u64> {
    let cutoff = (laravel::now() - keep).timestamp();

    db::table("access_tokens")
        .filter(col("expires_at").lt(cutoff))
        .delete()
        .await
}

fn hash_token(plain: &str) -> String {
    hex::encode(Sha256::digest(plain.as_bytes()))
}
