//! Helpers shared by the feature tests. Each `tests/*.rs` file is its own crate and adds `mod common;`.
#![allow(dead_code)]

use app::modules::auth::application;
use app::modules::auth::domain::User;

pub use app::testing::API_KEY;

/// An access token for `user`, as if they had just signed in.
pub async fn access_token(user: &User) -> String {
    application::issue_token_pair(user.clone(), "web", None)
        .await
        .expect("issue a token pair")
        .access_token
}

/// The `token` query value of a reset-password link.
pub fn reset_token(link: &str) -> String {
    let query = link.split_once('?').map(|(_, query)| query).unwrap_or_default();
    let values: Vec<(String, String)> = serde_urlencoded::from_str(query).expect("a query string");

    values
        .into_iter()
        .find(|(key, _)| key == "token")
        .map(|(_, token)| token)
        .expect("a token in the reset link")
}

/// A staff member with `role` and their access token.
pub async fn staff(role: app::modules::auth::domain::Role) -> (User, String) {
    let user = User::factory()
        .with_role(role)
        .create()
        .await
        .expect("create a staff member");
    let token = access_token(&user).await;

    (user, token)
}
