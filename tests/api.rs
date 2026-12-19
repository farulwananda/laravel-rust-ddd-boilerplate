use app::modules::auth::domain::{Role, User};
use app::modules::catalog::domain::Product;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_health_check_needs_no_app_key(app: Application) {
    app.get("/up").await.assert_ok();
}

#[laravel::test]
async fn client_routes_reject_a_missing_app_key(app: Application) {
    app.get("/api/v1/auth/me")
        .await
        .assert_unauthorized()
        .assert_json(json!({
            "code": 401,
            "success": false,
            "message": "Aplikasi ini tidak dikenali. Muat ulang halaman lalu coba lagi.",
        }));
}

#[laravel::test]
async fn client_routes_reject_a_wrong_app_key(app: Application) {
    app.get("/api/v1/auth/me")
        .header("x-api-key", "wrong")
        .await
        .assert_unauthorized();
}

#[laravel::test]
async fn unknown_routes_answer_in_indonesian(app: Application) {
    app.get("/api/v1/nothing-here")
        .header("x-api-key", app::testing::API_KEY)
        .await
        .assert_not_found()
        .assert_json(json!({ "code": 404, "success": false, "message": "Data tidak ditemukan." }))
        .assert_json_path_where("server_time", |time: String| time.len() == "2006-01-02 15:04:05".len());
}

#[laravel::test]
async fn responses_carry_security_headers(app: Application) {
    app.get("/api/v1/nothing-here")
        .await
        .assert_header("x-content-type-options", "nosniff")
        .assert_header("x-frame-options", "DENY")
        .assert_header_present("referrer-policy")
        .assert_header_present("permissions-policy");
}

#[laravel::test]
async fn validation_errors_use_the_envelope(app: Application) {
    app.post("/api/v1/auth/login")
        .header("x-api-key", app::testing::API_KEY)
        .json(json!({}))
        .await
        .assert_unprocessable()
        .assert_json(json!({ "success": false, "message": "Ada data yang perlu diperbaiki." }))
        .assert_json_path("data.email.0", "Email wajib diisi.");
}

#[laravel::test]
async fn throttled_requests_keep_the_retry_header(app: Application) {
    app.freeze_second();
    let mut throttled = None;
    for _ in 0..100 {
        let response = app
            .post("/api/v1/auth/login")
            .header("x-api-key", app::testing::API_KEY)
            .json(json!({}))
            .await;
        if response.status() == 429 {
            throttled = Some(response);
            break;
        }
    }

    throttled
        .expect("login attempts are throttled")
        .assert_json_path("code", 429)
        .assert_header_present("retry-after");
}

fn app_behind_trusted_hosts() -> Application {
    app::testing::configure()
        .with_env("APP_TRUSTED_HOSTS", "api.example.com")
        .with_env("CORS_ALLOWED_ORIGINS", "https://app.example.com")
        .create()
}

#[laravel::test(app = app_behind_trusted_hosts)]
async fn untrusted_hosts_and_origins_are_refused(app: Application) {
    let get = |url: &'static str| {
        app.get(url)
            .header("x-api-key", app::testing::API_KEY)
            .with_ip([10, 0, 0, 5])
    };

    get("http://evil.example.net/api/v1/categories")
        .await
        .assert_status(400)
        .assert_json_path("code", 400);
    get("http://api.example.com/api/v1/categories")
        .header("origin", "https://evil.example.net")
        .await
        .assert_forbidden();
    get("http://api.example.com/api/v1/categories")
        .header("origin", "https://app.example.com")
        .await
        .assert_ok()
        .assert_header("access-control-allow-origin", "https://app.example.com");
}

/// The container healthcheck calls 127.0.0.1 from inside the container; `/up` itself skips the middleware anyway.
#[laravel::test(app = app_behind_trusted_hosts)]
async fn loopback_calls_skip_the_trusted_host_check(app: Application) {
    let get = |url: &'static str, ip: [u8; 4]| app.get(url).header("x-api-key", app::testing::API_KEY).with_ip(ip);

    get("http://127.0.0.1/api/v1/categories", [10, 0, 0, 5])
        .await
        .assert_status(400);
    get("http://127.0.0.1/api/v1/categories", [127, 0, 0, 1])
        .await
        .assert_ok();
    get("http://127.0.0.1/up", [10, 0, 0, 5]).await.assert_ok();
}

#[laravel::test]
async fn text_booleans_are_read_as_booleans(app: Application) {
    let admin = User::factory().with_role(Role::Admin).create().await.unwrap();
    let token = app::modules::auth::application::issue_token_pair(admin, "web", None)
        .await
        .unwrap()
        .access_token;
    Product::factory().count(2).create().await.unwrap();
    Product::factory().inactive().create().await.unwrap();

    app.get("/api/backoffice/v1/products?is_active=1")
        .header("x-api-key", app::testing::API_KEY)
        .token(&token)
        .await
        .assert_json_count_at("data", 2);
}
