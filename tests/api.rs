use laravel::testing::prelude::*;

#[laravel::test]
async fn the_health_check_needs_no_app_key(app: Application) {
    app.get("/up").await.assert_ok();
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
