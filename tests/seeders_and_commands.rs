mod common;

use app::modules::auth::application::issue_token_pair;
use app::modules::auth::domain::User;
use app::modules::catalog::domain::Category;
use app::seeders;
use common::API_KEY;
use laravel::prelude::*;
use laravel::testing::prelude::*;

#[laravel::test]
async fn syncing_roles_is_idempotent(app: Application) {
    app.command("auth:sync-roles").await.assert_successful();
    let roles = laravel::db::table("roles").count().await.unwrap();
    let permissions = laravel::db::table("permissions").count().await.unwrap();
    app.command("auth:sync-roles").await.assert_successful();

    app.assert_database_count("roles", roles).await;
    app.assert_database_count("permissions", permissions).await;
    app.assert_database_has("roles", json!({ "name": "catalog-manager" }))
        .await;
    app.assert_database_has("permissions", json!({ "name": "orders.view" }))
        .await;
}

#[laravel::test]
async fn pruning_tokens_keeps_live_ones(app: Application) {
    let user = User::factory().create().await.unwrap();
    issue_token_pair(user.clone(), "old", None).await.unwrap();
    app.travel(32.days());
    let live = issue_token_pair(user, "web", None).await.unwrap();

    app.command("auth:prune-tokens").await.assert_successful();

    app.assert_database_missing("access_tokens", json!({ "name": "old" }))
        .await;
    app.post("/api/v1/auth/refresh")
        .header("x-api-key", API_KEY)
        .token(&live.refresh_token)
        .await
        .assert_ok();
}

#[laravel::test]
async fn seeding_creates_the_staff_accounts(app: Application) {
    app.seed(seeders::auth).await;

    app.assert_database_has("users", json!({ "email": "superadmin@example.com" }))
        .await;
    app.assert_database_has("users", json!({ "email": "support@example.com" }))
        .await;
}

#[laravel::test]
async fn seeding_creates_the_demo_catalog(app: Application) {
    app.seed(seeders::catalog).await;

    assert!(Category::query().count().await.unwrap() > 0);
    app.assert_database_has("products", json!({ "name": "Kopi Gayo 250g", "is_active": true }))
        .await;
}

#[laravel::test]
async fn pruning_activity_keeps_the_last_year(app: Application) {
    let old = Category::factory().create().await.unwrap();
    app.travel(366.days());
    let recent = Category::factory().create().await.unwrap();

    app.command("activity:prune").await.assert_successful();

    app.assert_database_missing("activity_log", json!({ "subject_id": old.id }))
        .await;
    app.assert_database_has("activity_log", json!({ "subject_id": recent.id }))
        .await;
}
