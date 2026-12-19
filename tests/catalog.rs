mod common;

use app::modules::auth::domain::Role;
use app::modules::catalog::domain::{Category, Product};
use common::{API_KEY, staff};
use laravel::db::{self, col};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

fn is_slug(value: &str) -> bool {
    !value.is_empty()
        && value
            .split('-')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
}

#[laravel::test]
async fn clients_see_active_products_filtered_by_category(app: Application) {
    let category = Category::factory().create().await.unwrap();
    Product::factory()
        .for_(Product::category, &category)
        .count(2)
        .create()
        .await
        .unwrap();
    Product::factory()
        .inactive()
        .for_(Product::category, &category)
        .create()
        .await
        .unwrap();
    Product::factory().create().await.unwrap();

    app.get(format!("/api/v1/products?category_id={}", category.public_id))
        .header("x-api-key", API_KEY)
        .await
        .assert_ok()
        .assert_json_count_at("data", 2)
        .assert_json_missing_path("data.0.stock")
        .assert_json_path("data.0.in_stock", true)
        .assert_json_path("data.0.category.id", category.public_id.to_string());

    app.get(format!("/api/v1/categories/{}", category.public_id))
        .header("x-api-key", API_KEY)
        .await
        .assert_ok()
        .assert_json_path("data.products_count", 2);
}

#[laravel::test]
async fn clients_cannot_see_a_hidden_product(app: Application) {
    let product = Product::factory().inactive().create().await.unwrap();

    app.get(format!("/api/v1/products/{}", product.public_id))
        .header("x-api-key", API_KEY)
        .await
        .assert_not_found();
}

#[laravel::test]
async fn the_client_catalog_is_read_only(app: Application) {
    app.post("/api/v1/categories")
        .header("x-api-key", API_KEY)
        .json(json!({ "name": "Minuman" }))
        .await
        .assert_status(405);
}

#[laravel::test]
async fn support_can_view_but_not_change_the_catalog(app: Application) {
    let (_, token) = staff(Role::Support).await;

    app.get("/api/backoffice/v1/products")
        .header("x-api-key", API_KEY)
        .token(&token)
        .await
        .assert_ok();
    app.post("/api/backoffice/v1/categories")
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "name": "Minuman" }))
        .await
        .assert_forbidden();
}

#[laravel::test]
async fn admins_create_products(app: Application) {
    let (_, token) = staff(Role::Admin).await;
    let category = Category::factory().create().await.unwrap();

    app.post("/api/backoffice/v1/products")
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "category_id": category.public_id, "name": "Kopi Gayo", "price": 85000, "stock": 10 }))
        .await
        .assert_created()
        .assert_json_path("message", "Produk berhasil dibuat.")
        .assert_json_path("data.name", "Kopi Gayo")
        .assert_json_path("data.stock", 10)
        .assert_json_path("data.is_active", true)
        .assert_json_path("data.category.id", category.public_id.to_string());
}

#[laravel::test]
async fn products_can_start_with_no_stock(app: Application) {
    let (_, token) = staff(Role::Admin).await;
    let category = Category::factory().create().await.unwrap();

    app.post("/api/backoffice/v1/products")
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({
            "category_id": category.public_id.to_string().to_uppercase(),
            "name": "Kopi Gayo",
            "price": 85000,
            "stock": 0,
            "is_active": "false",
        }))
        .await
        .assert_created()
        .assert_json_path("data.stock", 0)
        .assert_json_path("data.is_active", false);
}

#[laravel::test]
async fn product_validation(app: Application) {
    let (_, token) = staff(Role::Admin).await;

    app.post("/api/backoffice/v1/products")
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "category_id": "01ARZ3NDEKTSV4RRFFQ69G5FAV", "name": "", "price": 0, "stock": -1 }))
        .await
        .assert_unprocessable()
        .assert_json_path("data.category_id.0", "Kategori yang dipilih tidak ditemukan.")
        .assert_json_path("data.name.0", "Nama wajib diisi.")
        .assert_json_path("data.price.0", "Harga minimal 1.")
        .assert_json_path("data.stock.0", "Stok minimal 0.");
}

#[laravel::test]
async fn a_category_with_products_cannot_be_deleted(app: Application) {
    let (_, token) = staff(Role::Admin).await;

    let created = app
        .post("/api/backoffice/v1/categories")
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "name": "Minuman Dingin" }))
        .await
        .assert_created()
        .assert_json_path("data.slug", "minuman-dingin")
        .json();
    let id = created["data"]["id"].as_str().unwrap().to_owned();
    app.post("/api/backoffice/v1/products")
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "category_id": id, "name": "Es Kopi", "price": 20000, "stock": 1 }))
        .await
        .assert_created();

    app.delete(format!("/api/backoffice/v1/categories/{id}"))
        .header("x-api-key", API_KEY)
        .token(&token)
        .await
        .assert_unprocessable()
        .assert_json_path(
            "data.category.0",
            "Kategori ini masih punya produk. Pindahkan atau hapus produknya terlebih dahulu.",
        );

    let empty = Category::factory().create().await.unwrap();
    app.delete(format!("/api/backoffice/v1/categories/{}", empty.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("message", "Kategori berhasil dihapus.");
}

#[laravel::test]
async fn renaming_keeps_product_slugs_but_not_category_slugs(app: Application) {
    let (_, token) = staff(Role::Admin).await;
    let category = create!(Category::factory() { name: "Kopi" }).await.unwrap();
    let product = create!(Product::factory() { category: &category, name: "Kopi Gayo" })
        .await
        .unwrap();

    let namesake = create!(Product::factory() { category: &category, name: "Kopi Gayo" })
        .await
        .unwrap();
    for slug in [&product.slug, &namesake.slug] {
        assert!(
            slug.starts_with("kopi-gayo-") && is_slug(slug),
            "unexpected product slug {slug}"
        );
    }
    assert_ne!(product.slug, namesake.slug);

    app.put(format!("/api/backoffice/v1/categories/{}", category.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "name": "Kopi Nusantara" }))
        .await
        .assert_ok()
        .assert_json_path("data.slug", "kopi-nusantara");
    app.put(format!("/api/backoffice/v1/products/{}", product.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "category_id": category.public_id, "name": "Kopi Gayo Premium", "price": 90000, "stock": 5 }))
        .await
        .assert_ok()
        .assert_json_path("data.slug", product.slug.as_str());
}

#[laravel::test]
async fn an_edit_without_is_active_keeps_a_hidden_product_hidden(app: Application) {
    let (_, token) = staff(Role::Admin).await;
    let product = Product::factory().inactive().create().await.unwrap();

    app.put(format!("/api/backoffice/v1/products/{}", product.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({
            "category_id": Category::find(product.category_id).await.unwrap().unwrap().public_id,
            "name": product.name,
            "price": 5000,
            "stock": 1,
        }))
        .await
        .assert_ok()
        .assert_json_path("data.is_active", false);
}

#[laravel::test]
async fn category_names_must_make_distinct_slugs(app: Application) {
    let (_, token) = staff(Role::Admin).await;
    create!(Category::factory() { name: "Kopi Susu" }).await.unwrap();

    app.post("/api/backoffice/v1/categories")
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "name": "Kopi & Susu" }))
        .await
        .assert_unprocessable()
        .assert_json_path("data.name.0", "Nama sudah dipakai.");
}

#[laravel::test]
async fn names_without_letters_still_get_a_slug(app: Application) {
    let (_, token) = staff(Role::Admin).await;
    let post = |path: &'static str, body: Value| app.post(path).header("x-api-key", API_KEY).token(&token).json(body);

    post("/api/backoffice/v1/categories", json!({ "name": ["Kopi"] }))
        .await
        .assert_unprocessable();
    let first = post("/api/backoffice/v1/categories", json!({ "name": "!!!" }))
        .await
        .assert_created()
        .assert_json_path_where("data.slug", |slug: String| is_slug(&slug))
        .json();
    let first_slug = first["data"]["slug"].as_str().unwrap().to_owned();
    post("/api/backoffice/v1/categories", json!({ "name": "???" }))
        .await
        .assert_created()
        .assert_json_path_where("data.slug", move |slug: String| is_slug(&slug) && slug != first_slug);
    post(
        "/api/backoffice/v1/products",
        json!({ "category_id": first["data"]["id"], "name": "!!!", "price": 1000, "stock": 1 }),
    )
    .await
    .assert_created()
    .assert_json_path_where("data.slug", |slug: String| is_slug(&slug));
}

#[laravel::test]
async fn catalog_changes_are_logged_with_their_causer(app: Application) {
    let (admin, token) = staff(Role::Admin).await;
    let product = create!(Product::factory() { price: 10_000i64 }).await.unwrap();
    let category = Category::find(product.category_id).await.unwrap().unwrap();

    app.put(format!("/api/backoffice/v1/products/{}", product.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({
            "category_id": category.public_id,
            "name": product.name,
            "description": product.description,
            "price": 12000,
            "stock": product.stock,
        }))
        .await
        .assert_ok();

    let properties = latest_activity(&app, "product", product.id, admin.id).await;
    assert_eq!(properties["attributes"], json!({ "price": 12000 }));
    assert_eq!(properties["old"], json!({ "price": 10000 }));
}

#[laravel::test]
async fn a_category_rename_is_logged_with_its_slug(app: Application) {
    let (admin, token) = staff(Role::Admin).await;
    let category = create!(Category::factory() { name: "Kopi" }).await.unwrap();

    app.put(format!("/api/backoffice/v1/categories/{}", category.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "name": "Kopi Nusantara" }))
        .await
        .assert_ok();

    let properties = latest_activity(&app, "category", category.id, admin.id).await;
    assert_eq!(
        properties["attributes"],
        json!({ "name": "Kopi Nusantara", "slug": "kopi-nusantara" })
    );
}

#[laravel::test]
async fn public_ids_are_lowercase_ulids_found_in_either_case(app: Application) {
    let item = Product::factory().create().await.unwrap();
    let id = item.public_id.to_string();

    assert!(id.len() == 26 && id.chars().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase()));
    app.get(format!("/api/v1/products/{}", id.to_uppercase()))
        .header("x-api-key", API_KEY)
        .await
        .assert_ok()
        .assert_json_path("data.id", id.as_str());
    app.get(format!("/api/v1/products/{}", item.id))
        .header("x-api-key", API_KEY)
        .await
        .assert_not_found();
}

#[laravel::test]
async fn list_filters_are_normalized_like_other_input(app: Application) {
    let item = Product::factory().create().await.unwrap();
    Product::factory().create().await.unwrap();
    let category = Category::find(item.category_id).await.unwrap().unwrap();

    app.get(format!(
        "/api/v1/products?category_id={}",
        category.public_id.to_string().to_uppercase()
    ))
    .header("x-api-key", API_KEY)
    .await
    .assert_json_count_at("data", 1)
    .assert_json_path("data.0.id", item.public_id.to_string());
    app.get(format!(
        "/api/v1/products?search=%20{}%20",
        item.name.replace(' ', "%20")
    ))
    .header("x-api-key", API_KEY)
    .await
    .assert_json_count_at("data", 1)
    .assert_json_path("data.0.id", item.public_id.to_string());
}

/// The properties of the newest catalog update of the subject, after checking its causer.
async fn latest_activity(app: &Application, subject_type: &str, subject_id: u64, causer_id: u64) -> Value {
    app.assert_database_has(
        "activity_log",
        json!({
            "log_name": "catalog",
            "event": "updated",
            "subject_type": subject_type,
            "subject_id": subject_id,
            "causer_id": causer_id,
        }),
    )
    .await;

    let properties: String = db::table("activity_log")
        .filter(col("subject_type").eq(subject_type) & col("subject_id").eq(subject_id) & col("event").eq("updated"))
        .order_by(col("id").desc())
        .value("properties")
        .await
        .unwrap()
        .expect("an activity entry");

    serde_json::from_str(&properties).unwrap()
}
