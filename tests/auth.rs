mod common;

use app::modules::auth::application::{self, ResetPasswordMail};
use app::modules::auth::domain::User;
use common::{API_KEY, access_token, reset_token};
use laravel::http::client;
use laravel::mail;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn registering_returns_a_token_pair(app: Application) {
    let response = app
        .post("/api/v1/auth/register")
        .header("x-api-key", API_KEY)
        .json(json!({
            "name": "Budi",
            "email": "Budi@Example.com",
            "password": "rahasia123",
            "password_confirmation": "rahasia123",
            "device_name": "iphone",
        }))
        .await
        .assert_created()
        .assert_json_path("message", "Pendaftaran berhasil.")
        .assert_json_path("data.token_type", "Bearer")
        .assert_json_path("data.user.email", "budi@example.com")
        .assert_json_path("data.user.has_password", true)
        .json();
    let data = &response["data"];
    let access = data["access_token"].as_str().unwrap().to_owned();
    let refresh = data["refresh_token"].as_str().unwrap().to_owned();

    app.get("/api/v1/auth/me")
        .header("x-api-key", API_KEY)
        .token(&access)
        .await
        .assert_ok()
        .assert_json_path("data.email", "budi@example.com");
    app.post("/api/v1/auth/refresh")
        .header("x-api-key", API_KEY)
        .token(&refresh)
        .await
        .assert_ok();
}

#[laravel::test]
async fn registering_rejects_a_taken_email_and_a_wrong_confirmation(app: Application) {
    create!(User::factory() { email: "budi@example.com" }).await.unwrap();

    app.post("/api/v1/auth/register")
        .header("x-api-key", API_KEY)
        .json(json!({
            "name": "Budi",
            "email": "budi@example.com",
            "password": "rahasia123",
            "password_confirmation": "beda",
            "device_name": "iphone",
        }))
        .await
        .assert_unprocessable()
        .assert_json_path("data.email.0", "Email sudah dipakai.")
        .assert_json_path("data.password.0", "Konfirmasi kata sandi tidak sama.");
}

#[laravel::test]
async fn logging_in(app: Application) {
    let user = User::factory().create().await.unwrap();

    app.post("/api/v1/auth/login")
        .header("x-api-key", API_KEY)
        .json(json!({ "email": user.email.to_uppercase(), "password": "password", "device_name": "web" }))
        .await
        .assert_ok()
        .assert_json_path("message", "Berhasil masuk.")
        .assert_json_path("data.user.id", user.public_id.to_string());
}

#[laravel::test]
async fn logging_in_with_a_wrong_password(app: Application) {
    let user = User::factory().create().await.unwrap();

    app.post("/api/v1/auth/login")
        .header("x-api-key", API_KEY)
        .json(json!({ "email": user.email, "password": "salah", "device_name": "web" }))
        .await
        .assert_unprocessable()
        .assert_json_path("data.email.0", "Email atau kata sandi salah.");
}

#[laravel::test]
async fn an_account_without_password_cannot_log_in_with_one(app: Application) {
    let user = User::factory().without_password().create().await.unwrap();

    app.post("/api/v1/auth/login")
        .header("x-api-key", API_KEY)
        .json(json!({ "email": user.email, "password": "password", "device_name": "web" }))
        .await
        .assert_unprocessable();
}

#[laravel::test]
async fn me_needs_an_access_token(app: Application) {
    let user = User::factory().create().await.unwrap();
    let token = access_token(&user).await;

    app.get("/api/v1/auth/me")
        .header("x-api-key", API_KEY)
        .await
        .assert_unauthorized();
    app.get("/api/v1/auth/me")
        .header("x-api-key", API_KEY)
        .token("bukan-token")
        .await
        .assert_unauthorized();
    app.get("/api/v1/auth/me")
        .header("x-api-key", API_KEY)
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("data.email", user.email.as_str());
}

#[laravel::test]
async fn refreshing_rotates_the_refresh_token(app: Application) {
    let user = User::factory().create().await.unwrap();
    let pair = application::issue_token_pair(user, "web", None).await.unwrap();

    // An access token is not a refresh token...
    app.post("/api/v1/auth/refresh")
        .header("x-api-key", API_KEY)
        .token(&pair.access_token)
        .await
        .assert_unauthorized();

    let old = pair.refresh_token.clone();
    app.post("/api/v1/auth/refresh")
        .header("x-api-key", API_KEY)
        .token(&pair.refresh_token)
        .await
        .assert_ok()
        .assert_json_path_where("data.refresh_token", move |token: String| token != old);

    // ...and the old pair is revoked, so it cannot be reused.
    app.post("/api/v1/auth/refresh")
        .header("x-api-key", API_KEY)
        .token(&pair.refresh_token)
        .await
        .assert_unauthorized();
    app.get("/api/v1/auth/me")
        .header("x-api-key", API_KEY)
        .token(&pair.access_token)
        .await
        .assert_unauthorized();
}

#[laravel::test]
async fn logging_out_revokes_the_session(app: Application) {
    let user = User::factory().create().await.unwrap();
    let pair = application::issue_token_pair(user, "web", None).await.unwrap();

    app.post("/api/v1/auth/logout")
        .header("x-api-key", API_KEY)
        .token(&pair.access_token)
        .await
        .assert_ok()
        .assert_json_path("message", "Berhasil keluar.");

    app.get("/api/v1/auth/me")
        .header("x-api-key", API_KEY)
        .token(&pair.access_token)
        .await
        .assert_unauthorized();
    app.post("/api/v1/auth/refresh")
        .header("x-api-key", API_KEY)
        .token(&pair.refresh_token)
        .await
        .assert_unauthorized();
}

#[laravel::test]
async fn logging_in_with_google_creates_a_verified_user(app: Application) {
    let _http = client::fake().prevent_stray_requests().with(
        "www.googleapis.com/*",
        json!({ "sub": "google-123", "email": "Sari@Gmail.com", "name": "Sari" }),
    );

    app.post("/api/v1/auth/google")
        .header("x-api-key", API_KEY)
        .json(json!({ "access_token": "ya29.token", "device_name": "web" }))
        .await
        .assert_ok()
        .assert_json_path("data.user.email", "sari@gmail.com")
        .assert_json_path("data.user.has_password", false);

    app.assert_database_has("users", json!({ "email": "sari@gmail.com", "google_id": "google-123" }))
        .await;
}

#[laravel::test]
async fn logging_in_with_google_links_an_existing_account(app: Application) {
    let user = User::factory().create().await.unwrap();
    let _http = client::fake().prevent_stray_requests().with(
        "www.googleapis.com/*",
        json!({ "sub": "google-456", "email": user.email }),
    );

    app.post("/api/v1/auth/google")
        .header("x-api-key", API_KEY)
        .json(json!({ "access_token": "ya29.token", "device_name": "web" }))
        .await
        .assert_ok()
        .assert_json_path("data.user.id", user.public_id.to_string());

    app.assert_database_count("users", 1).await;
    app.assert_database_has("users", json!({ "id": user.id, "google_id": "google-456" }))
        .await;
}

#[laravel::test]
async fn logging_in_with_an_invalid_google_token(app: Application) {
    let _http = client::fake()
        .prevent_stray_requests()
        .with("www.googleapis.com/*", client::response().status(401));

    app.post("/api/v1/auth/google")
        .header("x-api-key", API_KEY)
        .json(json!({ "access_token": "kedaluwarsa", "device_name": "web" }))
        .await
        .assert_unprocessable()
        .assert_json_path(
            "data.access_token.0",
            "Login Google gagal atau sudah kedaluwarsa. Coba masuk dengan Google lagi.",
        );
}

#[laravel::test]
async fn forgot_password_mails_a_frontend_link(app: Application) {
    let mail = mail::fake();
    let user = User::factory().create().await.unwrap();

    app.post("/api/v1/auth/forgot-password")
        .header("x-api-key", API_KEY)
        .json(json!({ "email": user.email }))
        .await
        .assert_ok()
        .assert_json_path(
            "message",
            "Jika email terdaftar, link untuk mengatur ulang kata sandi sudah dikirim.",
        );

    mail.assert_queued_where::<ResetPasswordMail>(|sent| {
        sent.has_to(user.email.as_str())
            && sent
                .mailable()
                .url
                .starts_with("https://app.example.test/reset-password?")
    });
}

#[laravel::test]
async fn forgot_password_does_not_reveal_unknown_emails(app: Application) {
    let mail = mail::fake();

    app.post("/api/v1/auth/forgot-password")
        .header("x-api-key", API_KEY)
        .json(json!({ "email": "tidakada@example.com" }))
        .await
        .assert_ok();

    mail.assert_nothing_sent();
}

#[laravel::test]
async fn resetting_the_password_revokes_every_token(app: Application) {
    let mail = mail::fake();
    let user = User::factory().create().await.unwrap();
    let signed_in = access_token(&user).await;

    app.post("/api/v1/auth/forgot-password")
        .header("x-api-key", API_KEY)
        .json(json!({ "email": user.email }))
        .await
        .assert_ok();
    let sent = mail.queued::<ResetPasswordMail>();
    assert_eq!(sent.len(), 1, "expected one reset mail");
    let token = reset_token(&sent[0].mailable().url);

    app.post("/api/v1/auth/reset-password")
        .header("x-api-key", API_KEY)
        .json(json!({
            "token": token,
            "email": user.email,
            "password": "barubaru1",
            "password_confirmation": "barubaru1",
        }))
        .await
        .assert_ok()
        .assert_json_path(
            "message",
            "Kata sandi berhasil diubah. Silakan masuk dengan kata sandi baru.",
        );

    app.get("/api/v1/auth/me")
        .header("x-api-key", API_KEY)
        .token(&signed_in)
        .await
        .assert_unauthorized();
    app.post("/api/v1/auth/login")
        .header("x-api-key", API_KEY)
        .json(json!({ "email": user.email, "password": "barubaru1", "device_name": "web" }))
        .await
        .assert_ok();
}

#[laravel::test]
async fn resetting_with_an_invalid_token(app: Application) {
    let user = User::factory().create().await.unwrap();

    app.post("/api/v1/auth/reset-password")
        .header("x-api-key", API_KEY)
        .json(json!({
            "token": "salah",
            "email": user.email,
            "password": "barubaru1",
            "password_confirmation": "barubaru1",
        }))
        .await
        .assert_unprocessable()
        .assert_json_path(
            "data.email.0",
            "Link atur ulang kata sandi tidak valid atau sudah kedaluwarsa. Minta link baru.",
        );
}
