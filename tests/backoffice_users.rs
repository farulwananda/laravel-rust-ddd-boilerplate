mod common;

use app::modules::auth::domain::{Role, User};
use common::{API_KEY, access_token};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_backoffice_needs_the_backoffice_permission(app: Application) {
    let customer = User::factory().create().await.unwrap();

    app.get("/api/backoffice/v1/me")
        .header("x-api-key", API_KEY)
        .await
        .assert_unauthorized();
    app.get("/api/backoffice/v1/me")
        .header("x-api-key", API_KEY)
        .token(&access_token(&customer).await)
        .await
        .assert_forbidden()
        .assert_json_path("success", false);
}

#[laravel::test]
async fn staff_see_their_permissions(app: Application) {
    let support = User::factory().with_role(Role::Support).create().await.unwrap();

    app.get("/api/backoffice/v1/me")
        .header("x-api-key", API_KEY)
        .token(&access_token(&support).await)
        .await
        .assert_ok()
        .assert_json_path("data.roles", json!(["support"]))
        .assert_json_path_where("data.permissions", |permissions: Vec<String>| {
            permissions.iter().any(|permission| permission == "users.view")
        });
}

#[laravel::test]
async fn listing_and_filtering_users(app: Application) {
    let admin = User::factory().with_role(Role::Admin).create().await.unwrap();
    create!(User::factory() { name: "Rina Kopi" }).await.unwrap();
    User::factory().create().await.unwrap();
    let token = access_token(&admin).await;
    let get = |path: &'static str| app.get(path).header("x-api-key", API_KEY).token(&token);

    get("/api/backoffice/v1/users")
        .await
        .assert_ok()
        .assert_json_count_at("data", 3)
        .assert_json_path("meta.total", 3);
    get("/api/backoffice/v1/users?search=rina")
        .await
        .assert_json_count_at("data", 1);
    get("/api/backoffice/v1/users?role=admin")
        .await
        .assert_json_count_at("data", 1)
        .assert_json_path("data.0.id", admin.public_id.to_string());
    get("/api/backoffice/v1/users?per_page=1")
        .await
        .assert_json_count_at("data", 1)
        .assert_json_path("meta.last_page", 3);
}

#[laravel::test]
async fn catalog_managers_cannot_manage_users(app: Application) {
    let manager = User::factory().with_role(Role::CatalogManager).create().await.unwrap();

    app.get("/api/backoffice/v1/users")
        .header("x-api-key", API_KEY)
        .token(&access_token(&manager).await)
        .await
        .assert_forbidden();
}

#[laravel::test]
async fn showing_a_user_by_public_id(app: Application) {
    let admin = User::factory().with_role(Role::Admin).create().await.unwrap();
    let user = User::factory().create().await.unwrap();
    let token = access_token(&admin).await;

    app.get(format!("/api/backoffice/v1/users/{}", user.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("data.email", user.email.as_str())
        .assert_json_path("data.roles", json!([]));
    app.get("/api/backoffice/v1/users/01ARZ3NDEKTSV4RRFFQ69G5FAV")
        .header("x-api-key", API_KEY)
        .token(&token)
        .await
        .assert_not_found();
}

#[laravel::test]
async fn assigning_roles_is_logged(app: Application) {
    let admin = User::factory().with_role(Role::Admin).create().await.unwrap();
    let user = User::factory().create().await.unwrap();

    app.put(format!("/api/backoffice/v1/users/{}/roles", user.public_id))
        .header("x-api-key", API_KEY)
        .token(&access_token(&admin).await)
        .json(json!({ "roles": ["support"] }))
        .await
        .assert_ok()
        .assert_json_path("message", "Peran pengguna berhasil diperbarui.")
        .assert_json_path("data.roles", json!(["support"]));

    app.assert_database_has(
        "activity_log",
        json!({ "log_name": "auth", "event": "updated", "causer_id": admin.id }),
    )
    .await;
}

#[laravel::test]
async fn assigning_roles_rejects_unknown_roles(app: Application) {
    let admin = User::factory().with_role(Role::Admin).create().await.unwrap();
    let user = User::factory().create().await.unwrap();

    app.put(format!("/api/backoffice/v1/users/{}/roles", user.public_id))
        .header("x-api-key", API_KEY)
        .token(&access_token(&admin).await)
        .json(json!({ "roles": ["raja"] }))
        .await
        .assert_unprocessable()
        .assert_see("Peran yang dipilih tidak tersedia.");
}

#[laravel::test]
async fn only_super_admins_grant_super_admin(app: Application) {
    let admin = User::factory().with_role(Role::Admin).create().await.unwrap();
    let user = User::factory().create().await.unwrap();

    app.put(format!("/api/backoffice/v1/users/{}/roles", user.public_id))
        .header("x-api-key", API_KEY)
        .token(&access_token(&admin).await)
        .json(json!({ "roles": ["super-admin"] }))
        .await
        .assert_forbidden()
        .assert_json_path("message", "Hanya super admin yang bisa mengubah peran super admin.");
}

#[laravel::test]
async fn super_admins_cannot_demote_themselves(app: Application) {
    let root = User::factory().with_role(Role::SuperAdmin).create().await.unwrap();

    app.put(format!("/api/backoffice/v1/users/{}/roles", root.public_id))
        .header("x-api-key", API_KEY)
        .token(&access_token(&root).await)
        .json(json!({ "roles": ["admin"] }))
        .await
        .assert_forbidden()
        .assert_json_path(
            "message",
            "Kamu tidak bisa melepas peran super admin dari akunmu sendiri.",
        );
}
