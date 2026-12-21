mod common;

use app::modules::auth::domain::{Role, User};
use app::modules::catalog::domain::Product;
use app::modules::order::application::{self, Line, OrderPaidMail};
use app::modules::order::domain::Order;
use common::{API_KEY, access_token, staff};
use laravel::model::create;
use laravel::prelude::*;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::{db, mail};

async fn product(price: i64, stock: i64) -> Product {
    create!(Product::factory() { price, stock }).await.unwrap()
}

async fn stock_of(product: &Product) -> i64 {
    Product::find(product.id).await.unwrap().unwrap().stock
}

async fn customer() -> (User, String) {
    let user = User::factory().create().await.unwrap();
    let token = access_token(&user).await;

    (user, token)
}

fn order_of(user: &User) -> app::modules::order::domain::OrderFactory {
    Order::factory().for_customer(user.id, user.public_id)
}

#[laravel::test]
async fn placing_an_order_snapshots_prices_and_reserves_stock(app: Application) {
    let (_, token) = customer().await;
    let (coffee, tea) = (product(50_000, 10).await, product(20_000, 5).await);

    app.post("/api/v1/orders")
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "items": [
            { "product_id": coffee.public_id, "quantity": 2 },
            { "product_id": tea.public_id.to_string().to_uppercase(), "quantity": 1 },
            { "product_id": coffee.public_id, "quantity": 1 },
        ] }))
        .await
        .assert_created()
        .assert_json_path("message", "Pesanan berhasil dibuat.")
        .assert_json_path("data.status", "pending")
        .assert_json_path("data.total_amount", 170_000)
        .assert_json_count_at("data.items", 2)
        .assert_json_path("data.items.0.product_id", coffee.public_id.to_string())
        .assert_json_path("data.items.0.quantity", 3);

    assert_eq!(stock_of(&coffee).await, 7);
    assert_eq!(stock_of(&tea).await, 4);
}

#[laravel::test]
async fn a_new_order_gets_a_payment_deadline(app: Application) {
    app.travel_to("2026-01-01T00:00:00Z".parse::<Timestamp>().unwrap());
    app.freeze_second();
    let (_, token) = customer().await;
    let item = product(10_000, 5).await;

    app.post("/api/v1/orders")
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "items": [{ "product_id": item.public_id, "quantity": 1 }] }))
        .await
        .assert_created()
        .assert_json_path("data.expires_at", "2026-01-01T01:00:00+00:00");
}

#[laravel::test]
async fn an_order_above_the_stock_keeps_stock_unchanged(app: Application) {
    let (_, token) = customer().await;
    let tea = product(20_000, 5).await;
    let coffee = create!(Product::factory() { name: "Kopi Gayo", stock: 1i64 })
        .await
        .unwrap();

    app.post("/api/v1/orders")
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "items": [
            { "product_id": tea.public_id, "quantity": 2 },
            { "product_id": coffee.public_id, "quantity": 3 },
        ] }))
        .await
        .assert_unprocessable()
        .assert_json_path("data.items.0", "Stok Kopi Gayo tinggal 1.");

    assert_eq!(stock_of(&tea).await, 5);
    app.assert_database_count("orders", 0).await;
}

#[laravel::test]
async fn the_reserved_stock_comes_back_when_the_order_cannot_be_created(app: Application) {
    let (_, token) = customer().await;
    let coffee = product(50_000, 10).await;
    db::query!("DROP TABLE order_items").statement().await.unwrap();

    app.post("/api/v1/orders")
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "items": [{ "product_id": coffee.public_id, "quantity": 3 }] }))
        .await
        .assert_server_error();

    assert_eq!(stock_of(&coffee).await, 10);
    app.assert_database_count("orders", 0).await;
}

#[laravel::test]
async fn hidden_products_cannot_be_ordered(app: Application) {
    let (_, token) = customer().await;
    let hidden = Product::factory().inactive().create().await.unwrap();

    app.post("/api/v1/orders")
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "items": [{ "product_id": hidden.public_id, "quantity": 1 }] }))
        .await
        .assert_unprocessable()
        .assert_json_path(
            "data.items.0",
            "Ada produk yang sudah tidak tersedia. Muat ulang halaman lalu pilih lagi.",
        );
}

#[laravel::test]
async fn order_lines_are_validated(app: Application) {
    let (_, token) = customer().await;
    let post = |body: serde_json::Value| {
        app.post("/api/v1/orders")
            .header("x-api-key", API_KEY)
            .token(&token)
            .json(body)
    };

    post(json!({ "items": [] })).await.assert_unprocessable();
    post(json!({ "items": [{ "product_id": "bukan", "quantity": 0 }] }))
        .await
        .assert_unprocessable()
        .assert_see("Produk tidak valid.")
        .assert_see("Jumlah minimal 1.");
}

#[laravel::test]
async fn orders_need_a_signed_in_customer(app: Application) {
    app.get("/api/v1/orders")
        .header("x-api-key", API_KEY)
        .await
        .assert_unauthorized();
}

#[laravel::test]
async fn customers_see_only_their_own_orders(app: Application) {
    let (owner, token) = customer().await;
    let theirs = order_of(&owner).create().await.unwrap();
    let (other, other_token) = customer().await;
    order_of(&other).create().await.unwrap();

    app.get("/api/v1/orders")
        .header("x-api-key", API_KEY)
        .token(&token)
        .await
        .assert_ok()
        .assert_json_count_at("data", 1);
    app.get(format!("/api/v1/orders/{}", theirs.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .await
        .assert_ok();
    app.get(format!("/api/v1/orders/{}", theirs.public_id))
        .header("x-api-key", API_KEY)
        .token(&other_token)
        .await
        .assert_forbidden();
}

#[laravel::test]
async fn an_order_past_its_deadline_shows_as_expired(app: Application) {
    let (owner, token) = customer().await;
    let late = order_of(&owner).past_deadline().create().await.unwrap();

    app.get(format!("/api/v1/orders/{}", late.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .await
        .assert_json_path("data.status", "expired");
}

#[laravel::test]
async fn expiring_orders_waits_for_the_grace_period_and_puts_stock_back(app: Application) {
    let (customer, _) = customer().await;
    let item = product(10_000, 10).await;
    let placed = application::place_order(
        customer.id,
        &[Line {
            product_id: item.public_id,
            quantity: 3,
        }],
    )
    .await
    .unwrap();
    let paid = order_of(&customer).paid().past_deadline().create().await.unwrap();

    app.travel_to(placed.expires_at + 2.minutes());
    app.command("orders:expire").await.assert_successful();
    app.assert_database_has("orders", json!({ "id": placed.id, "status": "pending" }))
        .await;

    app.travel_to(placed.expires_at + 6.minutes());
    app.command("orders:expire")
        .await
        .assert_successful()
        .assert_error_output_contains("Expired 1 order(s).");

    app.assert_database_has("orders", json!({ "id": placed.id, "status": "expired" }))
        .await;
    app.assert_database_has("orders", json!({ "id": paid.id, "status": "paid" }))
        .await;
    assert_eq!(stock_of(&item).await, 10);
}

#[laravel::test]
async fn paying_an_order_emails_a_receipt_once_in_indonesian(app: Application) {
    app.travel_to("2026-12-18T07:05:00Z".parse::<Timestamp>().unwrap());
    let mail = mail::fake();
    let (customer, _) = customer().await;
    let item = create!(Product::factory() { name: "Kopi Gayo", price: 85_000i64, stock: 5i64 })
        .await
        .unwrap();
    let placed = application::place_order(
        customer.id,
        &[Line {
            product_id: item.public_id,
            quantity: 2,
        }],
    )
    .await
    .unwrap();

    for _ in 0..2 {
        application::mark_paid(placed.public_id).await.unwrap();
    }

    app.assert_database_has("orders", json!({ "id": placed.id, "status": "paid" }))
        .await;
    mail.assert_sent_times::<OrderPaidMail>(1);
    mail.assert_sent_where::<OrderPaidMail>(|sent| {
        let html = sent.html().unwrap_or_default();
        sent.has_to(customer.email.as_str())
            && sent.subject() == format!("Pembayaran pesanan {} berhasil", placed.number)
            && html.contains("Kopi Gayo")
            && html.contains("Rp170.000")
            && html.contains("18 Desember 2026, 14.05 WIB")
    });
}

#[laravel::test]
async fn staff_filter_orders_by_the_status_customers_see(app: Application) {
    let (_, token) = staff(Role::Admin).await;
    let (customer, _) = customer().await;
    let waiting = order_of(&customer).create().await.unwrap();
    let late = order_of(&customer).past_deadline().create().await.unwrap();
    let paid = order_of(&customer).paid().create().await.unwrap();
    let get = |url: &'static str| app.get(url).header("x-api-key", API_KEY).token(&token);

    get("/api/backoffice/v1/orders?status=pending")
        .await
        .assert_json_count_at("data", 1)
        .assert_json_path("data.0.id", waiting.public_id.to_string());
    get("/api/backoffice/v1/orders?status=expired")
        .await
        .assert_json_count_at("data", 1)
        .assert_json_path("data.0.id", late.public_id.to_string());
    get("/api/backoffice/v1/orders?status=paid")
        .await
        .assert_json_count_at("data", 1)
        .assert_json_path("data.0.user_id", customer.public_id.to_string())
        .assert_json_path("data.0.items_count", 0);
    app.get(format!("/api/backoffice/v1/orders/{}", paid.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("data.status", "paid");
}

#[laravel::test]
async fn catalog_managers_cannot_see_orders(app: Application) {
    let (_, token) = staff(Role::CatalogManager).await;

    app.get("/api/backoffice/v1/orders")
        .header("x-api-key", API_KEY)
        .token(&token)
        .await
        .assert_forbidden();
}

#[laravel::test]
async fn support_staff_can_see_orders_and_payments(app: Application) {
    let (_, token) = staff(Role::Support).await;

    for path in ["/api/backoffice/v1/orders", "/api/backoffice/v1/payments"] {
        app.get(path)
            .header("x-api-key", API_KEY)
            .token(&token)
            .await
            .assert_ok();
    }
}

#[laravel::test]
async fn the_same_idempotency_key_places_an_order_once(app: Application) {
    let (_, token) = customer().await;
    let item = create!(Product::factory() { stock: 10i64 }).await.unwrap();
    let post = |quantity: i64| {
        app.post("/api/v1/orders")
            .header("x-api-key", API_KEY)
            .header("idempotency-key", "order-key-1")
            .token(&token)
            .json(json!({ "items": [{ "product_id": item.public_id, "quantity": quantity }] }))
    };

    let first = post(2)
        .await
        .assert_created()
        .assert_header_missing("idempotent-replayed")
        .json();
    post(2)
        .await
        .assert_created()
        .assert_header("idempotent-replayed", "true")
        .assert_json_path("data.id", first["data"]["id"].clone());
    app.assert_database_count("orders", 1).await;
    app.assert_database_has("products", json!({ "id": item.id, "stock": 8 }))
        .await;

    post(1).await.assert_unprocessable().assert_json_path("success", false);
}

#[laravel::test]
async fn a_malformed_idempotency_key_is_refused(app: Application) {
    let (_, token) = customer().await;

    app.post("/api/v1/orders")
        .header("x-api-key", API_KEY)
        .header("idempotency-key", "bad key!")
        .token(&token)
        .json(json!({}))
        .await
        .assert_unprocessable()
        .assert_json_path(
            "message",
            "Kode pengaman permintaan tidak valid. Muat ulang halaman lalu coba lagi.",
        );
}

#[laravel::test]
async fn order_lines_outlive_their_product(app: Application) {
    let (_, token) = customer().await;
    let (_, admin) = staff(Role::Admin).await;
    let item = Product::factory().create().await.unwrap();
    let placed = app
        .post("/api/v1/orders")
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "items": [{ "product_id": item.public_id, "quantity": 1 }] }))
        .await
        .assert_created()
        .json();

    app.delete(format!("/api/backoffice/v1/products/{}", item.public_id))
        .header("x-api-key", API_KEY)
        .token(&admin)
        .await
        .assert_ok();

    app.get(format!("/api/v1/orders/{}", placed["data"]["id"].as_str().unwrap()))
        .header("x-api-key", API_KEY)
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("data.items.0.product_name", item.name.as_str())
        .assert_json_path("data.items.0.product_id", item.public_id.to_string());
}

#[laravel::test]
async fn a_customer_with_orders_cannot_be_deleted(_app: Application) {
    let (customer, _) = customer().await;
    order_of(&customer).create().await.unwrap();

    assert!(
        customer.delete().await.is_err(),
        "deleting a customer with orders should fail"
    );
}
