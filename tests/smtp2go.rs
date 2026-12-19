use base64::prelude::*;
use laravel::http::client;
use laravel::mail::{self, Attachment, Message};
use laravel::prelude::*;
use laravel::testing::prelude::*;

fn smtp2go_app() -> Application {
    app::testing::configure()
        .with_env("SMTP2GO_API_KEY", "api-test-key")
        .with_env("MAIL_FROM_ADDRESS", "noreply@example.com")
        .with_env("MAIL_FROM_NAME", "Toko")
        .create()
}

fn receipt() -> Message {
    Message::new()
        .cc("cc@example.com")
        .bcc("bcc@example.com")
        .subject("Pembayaran berhasil")
        .html("<p>Halo</p>")
        .attach(Attachment::from_bytes("isi", "nota.txt").content_type("text/plain"))
}

#[laravel::test(app = smtp2go_app)]
async fn smtp2go_sends_with_the_api_key(_app: Application) {
    let api = client::fake().prevent_stray_requests().with(
        "api.smtp2go.com/*",
        json!({ "request_id": "r1", "data": { "succeeded": 1, "failed": 0, "email_id": "e1" } }),
    );

    mail::mailer("smtp2go")
        .to(("budi@example.com", "Budi"))
        .send(receipt())
        .await
        .expect("the email is sent");

    let sent = api.sent();
    assert_eq!(sent.len(), 1);
    let request = &sent[0];
    assert_eq!(request.url(), "https://api.smtp2go.com/v3/email/send");
    assert_eq!(request.header("X-Smtp2go-Api-Key"), Some("api-test-key"));

    let body = request.data();
    assert_eq!(body["sender"], "Toko <noreply@example.com>");
    assert_eq!(body["to"][0], "Budi <budi@example.com>");
    assert_eq!(body["cc"][0], "cc@example.com");
    assert_eq!(body["bcc"][0], "bcc@example.com");
    assert_eq!(body["subject"], "Pembayaran berhasil");
    assert_eq!(body["html_body"], "<p>Halo</p>");
    assert_eq!(body["attachments"].as_array().map(Vec::len), Some(1));
    assert_eq!(body["attachments"][0]["filename"], "nota.txt");
    assert_eq!(body["attachments"][0]["fileblob"], BASE64_STANDARD.encode("isi"));
    assert_eq!(body["attachments"][0]["mimetype"], "text/plain");
}

#[laravel::test(app = smtp2go_app)]
async fn smtp2go_rejections_fail_the_send(_app: Application) {
    let _api = client::fake().prevent_stray_requests().with(
        "api.smtp2go.com/*",
        client::response()
            .status(401)
            .json(json!({ "data": { "error_code": "E_ApiResponseCodes.API_EXCEPTION", "error": "Invalid API key" } })),
    );

    let error = mail::mailer("smtp2go")
        .to("budi@example.com")
        .send(receipt())
        .await
        .expect_err("a rejected key fails the send");

    assert!(error.to_string().contains("Invalid API key"), "{error}");
}

#[laravel::test(app = smtp2go_app)]
async fn smtp2go_delivering_to_nobody_fails_the_send(_app: Application) {
    let _api = client::fake().prevent_stray_requests().with(
        "api.smtp2go.com/*",
        json!({ "data": { "succeeded": 0, "failed": 1, "failures": ["budi@example.com"] } }),
    );

    let result = mail::mailer("smtp2go").to("budi@example.com").send(receipt()).await;

    assert!(result.is_err(), "SMTP2GO delivered to nobody");
}
