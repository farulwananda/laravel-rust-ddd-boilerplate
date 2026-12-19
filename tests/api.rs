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
    for _ in 0..10 {
        app.post("/api/v1/auth/login")
            .header("x-api-key", app::testing::API_KEY)
            .json(json!({}))
            .await;
    }

    app.post("/api/v1/auth/login")
        .header("x-api-key", app::testing::API_KEY)
        .json(json!({}))
        .await
        .assert_status(429)
        .assert_json_path("code", 429)
        .assert_header_present("retry-after");
}
