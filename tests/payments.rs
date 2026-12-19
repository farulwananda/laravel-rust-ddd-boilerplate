mod common;

use std::sync::LazyLock;

use app::modules::auth::domain::{Role, User};
use app::modules::order::application::OrderPaidMail;
use app::modules::order::domain::Order;
use app::modules::payment::domain::{Payment, PaymentFactory, PaymentStatus};
use base64::prelude::*;
use common::{API_KEY, access_token, staff};
use hmac::{Hmac, KeyInit, Mac};
use laravel::http::client;
use laravel::mail;
use laravel::model::create;
use laravel::prelude::*;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use rsa::pkcs1::{EncodeRsaPrivateKey, LineEnding};
use rsa::pkcs1v15::{Signature, VerifyingKey};
use rsa::signature::Verifier;
use rsa::{PrivateKey, PublicKey};
use serde_json::Value;
use sha2::{Digest, Sha256, Sha512};

const DOKU_SECRET: &str = "test-client-secret";
const VA_NOTIFICATION_PATH: &str = "/api/webhooks/doku/virtual-account/notification";

/// A throwaway RSA key, made once per test binary since making one is slow.
static KEY: LazyLock<PrivateKey> = LazyLock::new(|| PrivateKey::new(&mut rand::rng(), 2048).expect("an RSA key"));

fn doku_sandbox() -> Application {
    let pem = KEY.to_pkcs1_pem(LineEnding::LF).expect("a PEM key");

    app::testing::configure()
        .with_env("DOKU_BASE_URL", "https://api-sandbox.doku.com")
        .with_env("DOKU_CLIENT_ID", "BRN-TEST")
        .with_env("DOKU_CLIENT_SECRET", DOKU_SECRET)
        .with_env("DOKU_PRIVATE_KEY_PATH", pem.as_str())
        .with_env("DOKU_VA_BCA_PARTNER_SERVICE_ID", "19008")
        .with_env("DOKU_QRIS_MERCHANT_ID", "M001")
        .with_env("DOKU_QRIS_TERMINAL_ID", "T001")
        .with_env("DOKU_QRIS_POSTAL_CODE", "12345")
        .create()
}

/// Answers the B2B token endpoint, then `transaction` for every other call.
fn fake_doku(transaction: Value) -> client::HttpFake {
    client::fake()
        .prevent_stray_requests()
        .with(
            "*/authorization/v1/access-token/b2b",
            json!({ "responseCode": "2007300", "accessToken": "b2b-token", "expiresIn": "900" }),
        )
        .with("*", transaction)
}

/// DOKU's symmetric signature written out from DOKU's docs, independent of the app's code:
/// base64(HMAC-SHA512(secret, "POST:path:token:hex(sha256(body)):timestamp")).
fn snap_signature(path: &str, token: &str, body: &[u8], stamp: &str) -> String {
    let body_hash = hex::encode(Sha256::digest(body));
    let mut mac = Hmac::<Sha512>::new_from_slice(DOKU_SECRET.as_bytes()).unwrap();
    mac.update(format!("POST:{path}:{token}:{body_hash}:{stamp}").as_bytes());

    BASE64_STANDARD.encode(mac.finalize().into_bytes())
}

async fn customer() -> (User, String) {
    let user = User::factory().create().await.unwrap();
    let token = access_token(&user).await;

    (user, token)
}

fn order_of(user: &User) -> app::modules::order::domain::OrderFactory {
    Order::factory().for_customer(user.id, user.public_id)
}

fn payment_of(order: &Order) -> PaymentFactory {
    Payment::factory().for_order(
        order.id,
        order.public_id,
        order.user_id,
        order.user_public_id,
        order.total_amount,
    )
}

async fn any_order() -> Order {
    order_of(&User::factory().create().await.unwrap())
        .create()
        .await
        .unwrap()
}

#[laravel::test(app = doku_sandbox)]
async fn creating_a_bca_virtual_account_sends_signed_snap_requests(app: Application) {
    let (customer, token) = customer().await;
    let unpaid = create!(order_of(&customer) { total_amount: 150_000i64 }).await.unwrap();
    let gateway = fake_doku(json!({ "responseCode": "2002700", "virtualAccountData": {
        "virtualAccountNo": "   190080000000001", "expiredDate": "2030-01-01T10:00:00+07:00",
    } }));

    app.post(format!("/api/v1/orders/{}/payments", unpaid.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "method": "virtual_account", "bank": "bca" }))
        .await
        .assert_created()
        .assert_json_path("message", "Pembayaran berhasil dibuat.")
        .assert_json_path("data.status", "pending")
        .assert_json_path("data.virtual_account_number", "190080000000001")
        .assert_json_path("data.amount", 150_000)
        .assert_json_path("data.expires_at", "2030-01-01T03:00:00+00:00");

    let public_key = PublicKey::from(&*KEY);
    gateway.assert_sent(|request| {
        if !request.url().ends_with("/access-token/b2b") {
            return false;
        }
        let stamp = request.header("x-timestamp").unwrap_or_default();
        let Ok(bytes) = BASE64_STANDARD.decode(request.header("x-signature").unwrap_or_default()) else {
            return false;
        };
        let Ok(signature) = Signature::try_from(bytes.as_slice()) else {
            return false;
        };

        VerifyingKey::<Sha256>::new(public_key.clone())
            .verify(format!("BRN-TEST|{stamp}").as_bytes(), &signature)
            .is_ok()
    });
    gateway.assert_sent(|request| {
        if !request.url().ends_with("/transfer-va/create-va") {
            return false;
        }
        let body = request.data();
        let expected = snap_signature(
            "/virtual-accounts/bi-snap-va/v1.1/transfer-va/create-va",
            "b2b-token",
            request.body(),
            request.header("x-timestamp").unwrap_or_default(),
        );

        request.header("x-signature") == Some(expected.as_str())
            && body["additionalInfo"]["channel"] == "VIRTUAL_ACCOUNT_BCA"
            && body["totalAmount"] == json!({ "value": "150000.00", "currency": "IDR" })
            && body["partnerServiceId"] == "   19008"
    });
}

#[laravel::test(app = doku_sandbox)]
async fn each_virtual_account_gets_a_random_customer_number(app: Application) {
    let (customer, token) = customer().await;
    let orders = order_of(&customer).count(2).create().await.unwrap();
    let gateway = fake_doku(json!({ "responseCode": "2002700", "virtualAccountData": {
        "virtualAccountNo": "   190080000000001",
    } }));

    for unpaid in &orders {
        app.post(format!("/api/v1/orders/{}/payments", unpaid.public_id))
            .header("x-api-key", API_KEY)
            .token(&token)
            .json(json!({ "method": "virtual_account", "bank": "bca" }))
            .await
            .assert_created();
    }

    let numbers: Vec<String> = gateway
        .sent()
        .iter()
        .filter(|request| request.url().ends_with("/transfer-va/create-va"))
        .map(|request| {
            let body = request.data();
            let number = body["customerNo"].as_str().unwrap_or_default().to_owned();
            assert!(
                number.len() == 10 && number.chars().all(|c| c.is_ascii_digit()),
                "customerNo {number}"
            );
            assert_eq!(body["virtualAccountNo"], format!("   19008{number}"));
            number
        })
        .collect();
    assert!(
        numbers.len() == 2 && numbers[0] != numbers[1],
        "want two different customer numbers: {numbers:?}"
    );
}

#[laravel::test(app = doku_sandbox)]
async fn creating_a_qris_payment(app: Application) {
    let (customer, token) = customer().await;
    let unpaid = order_of(&customer).create().await.unwrap();
    let _gateway = fake_doku(json!({ "responseCode": "2004700", "qrContent": "00020101021226..." }));

    app.post(format!("/api/v1/orders/{}/payments", unpaid.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "method": "qris" }))
        .await
        .assert_created()
        .assert_json_path("data.qr_content", "00020101021226...")
        .assert_json_path("data.bank", Value::Null);
}

#[laravel::test(app = doku_sandbox)]
async fn payment_methods_are_validated(app: Application) {
    let (customer, token) = customer().await;
    let unpaid = order_of(&customer).create().await.unwrap();
    let url = format!("/api/v1/orders/{}/payments", unpaid.public_id);
    let post = |body: Value| {
        app.post(url.as_str())
            .header("x-api-key", API_KEY)
            .token(&token)
            .json(body)
    };

    post(json!({ "method": "virtual_account" }))
        .await
        .assert_unprocessable()
        .assert_json_path("data.bank.0", "Bank wajib diisi.");
    post(json!({ "method": "qris", "bank": "bca" }))
        .await
        .assert_unprocessable()
        .assert_json_path("data.bank.0", "Bank tidak boleh diisi.");
    post(json!({ "method": "cash" }))
        .await
        .assert_unprocessable()
        .assert_json_path("data.method.0", "Metode pembayaran yang dipilih tidak tersedia.");
}

#[laravel::test(app = doku_sandbox)]
async fn a_pending_payment_is_reused(app: Application) {
    let (customer, token) = customer().await;
    let unpaid = order_of(&customer).create().await.unwrap();
    let existing = payment_of(&unpaid).create().await.unwrap();
    let gateway = client::fake().prevent_stray_requests();

    app.post(format!("/api/v1/orders/{}/payments", unpaid.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "method": "virtual_account", "bank": "bca" }))
        .await
        .assert_created()
        .assert_json_path("data.id", existing.public_id.to_string());
    gateway.assert_nothing_sent();
}

#[laravel::test(app = doku_sandbox)]
async fn only_the_customers_unpaid_orders_can_be_paid(app: Application) {
    let (customer, token) = customer().await;
    let someone_elses = any_order().await;
    let paid = order_of(&customer).paid().create().await.unwrap();
    let late = order_of(&customer).past_deadline().create().await.unwrap();
    let pay = |order: &Order| {
        app.post(format!("/api/v1/orders/{}/payments", order.public_id))
            .header("x-api-key", API_KEY)
            .token(&token)
            .json(json!({ "method": "qris" }))
    };

    pay(&someone_elses)
        .await
        .assert_unprocessable()
        .assert_json_path("data.order.0", "Pesanan tidak ditemukan.");
    pay(&paid).await.assert_unprocessable().assert_json_path(
        "data.order.0",
        format!("Pesanan {} sudah dibayar dan tidak bisa dibayar.", paid.number),
    );
    pay(&late).await.assert_unprocessable().assert_json_path(
        "data.order.0",
        format!("Pesanan {} sudah kedaluwarsa dan tidak bisa dibayar.", late.number),
    );
}

#[laravel::test(app = doku_sandbox)]
async fn a_refused_payment_is_marked_failed_and_answers_502(app: Application) {
    let (customer, token) = customer().await;
    let unpaid = order_of(&customer).create().await.unwrap();
    let _gateway = fake_doku(json!({ "responseCode": "4002701", "responseMessage": "Invalid Field Format" }));

    app.post(format!("/api/v1/orders/{}/payments", unpaid.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .json(json!({ "method": "virtual_account", "bank": "bca" }))
        .await
        .assert_status(502)
        .assert_json_path(
            "message",
            "Layanan pembayaran sedang gangguan. Coba lagi beberapa saat lagi.",
        );
    app.assert_database_has("payments", json!({ "order_id": unpaid.id, "status": "failed" }))
        .await;
}

#[laravel::test(app = doku_sandbox)]
async fn customers_see_only_their_own_payments(app: Application) {
    let (customer, token) = customer().await;
    let theirs = payment_of(&order_of(&customer).create().await.unwrap())
        .create()
        .await
        .unwrap();
    let someone_elses = payment_of(&any_order().await).create().await.unwrap();

    app.get(format!("/api/v1/payments/{}", theirs.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .await
        .assert_ok();
    app.get(format!("/api/v1/payments/{}", someone_elses.public_id))
        .header("x-api-key", API_KEY)
        .token(&token)
        .await
        .assert_forbidden();
}

#[laravel::test(app = doku_sandbox)]
async fn staff_see_the_gateway_payload_only_on_the_payment_detail(app: Application) {
    let (_, token) = staff(Role::Admin).await;
    let shown = create!(payment_of(&any_order().await) { gateway_payload: Some(json!({ "responseCode": "2002700" })) })
        .await
        .unwrap();
    let get = |url: String| app.get(url).header("x-api-key", API_KEY).token(&token);

    get("/api/backoffice/v1/payments".into())
        .await
        .assert_ok()
        .assert_json_missing_path("data.0.gateway_payload");
    get(format!("/api/backoffice/v1/payments/{}", shown.public_id))
        .await
        .assert_ok()
        .assert_json_path("data.gateway_payload.responseCode", "2002700");
    get("/api/backoffice/v1/payments?status=paid".into())
        .await
        .assert_json_count_at("data", 0);
}

/// Posts a DOKU notification signed with the test secret, or with `signature` when it is set.
async fn send_va_notification(app: &Application, body: Value, signature: Option<&str>) -> TestResponse {
    let payload = serde_json::to_vec(&body).unwrap();
    let stamp = laravel::now()
        .timestamp()
        .strftime("%Y-%m-%dT%H:%M:%S+00:00")
        .to_string();
    let signature = signature.map_or_else(
        || snap_signature(VA_NOTIFICATION_PATH, "doku-token", &payload, &stamp),
        str::to_owned,
    );

    app.post(VA_NOTIFICATION_PATH)
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .header("authorization", "Bearer doku-token")
        .header("x-timestamp", stamp)
        .header("x-signature", signature)
        .header("x-partner-id", "BRN-TEST")
        .body(payload)
        .await
}

fn va_notification(reference: &str, amount: Value) -> Value {
    json!({
        "partnerServiceId": "   19008",
        "customerNo": "0000000001",
        "virtualAccountNo": "   190080000000001",
        "virtualAccountName": "Budi",
        "trxId": reference,
        "paymentRequestId": "PRQ-1",
        "paidAmount": { "value": amount, "currency": "IDR" },
        "additionalInfo": { "channel": "VIRTUAL_ACCOUNT_BCA" },
    })
}

async fn pending_payment(reference: &str) -> Payment {
    let order = create!(order_of(&User::factory().create().await.unwrap()) { total_amount: 150_000i64 })
        .await
        .unwrap();

    create!(payment_of(&order) { reference }).await.unwrap()
}

#[laravel::test(app = doku_sandbox)]
async fn a_valid_notification_settles_the_payment_and_the_order(app: Application) {
    let mail = mail::fake();
    let pending = pending_payment("ORD-REF-1").await;

    send_va_notification(&app, va_notification("ORD-REF-1", json!("150000.00")), None)
        .await
        .assert_ok()
        .assert_json_path("responseCode", "2002500")
        .assert_json_path("virtualAccountData.paymentRequestId", "PRQ-1");

    app.assert_database_has("payments", json!({ "id": pending.id, "status": "paid" }))
        .await;
    app.assert_database_has("orders", json!({ "id": pending.order_id, "status": "paid" }))
        .await;
    send_va_notification(&app, va_notification("ORD-REF-1", json!("150000.00")), None)
        .await
        .assert_ok();
    mail.assert_sent_times::<OrderPaidMail>(1);
}

#[laravel::test(app = doku_sandbox)]
async fn a_notification_needs_no_app_key_but_a_valid_signature(app: Application) {
    let pending = pending_payment("ORD-REF-1").await;

    send_va_notification(&app, va_notification("ORD-REF-1", json!("150000.00")), Some("forged"))
        .await
        .assert_unauthorized()
        .assert_json_path("responseCode", "4012500");
    app.assert_database_has("payments", json!({ "id": pending.id, "status": "pending" }))
        .await;
}

#[laravel::test(app = doku_sandbox)]
async fn a_notification_with_another_amount_is_refused(app: Application) {
    let pending = pending_payment("ORD-REF-1").await;

    send_va_notification(&app, va_notification("ORD-REF-1", json!("1000.00")), None)
        .await
        .assert_not_found()
        .assert_json_path("responseCode", "4042512");
    app.assert_database_has("payments", json!({ "id": pending.id, "status": "pending" }))
        .await;
}

#[laravel::test(app = doku_sandbox)]
async fn a_notification_with_an_unreadable_amount_is_refused_as_malformed(app: Application) {
    let pending = pending_payment("ORD-REF-1").await;

    send_va_notification(&app, va_notification("ORD-REF-1", json!(150_000)), None)
        .await
        .assert_status(400)
        .assert_json_path("responseCode", "4002501");
    app.assert_database_has("payments", json!({ "id": pending.id, "status": "pending" }))
        .await;
}

#[laravel::test(app = doku_sandbox)]
async fn the_status_check_settles_a_paid_qris_payment_and_emails_the_customer(app: Application) {
    let mail = mail::fake();
    let customer = create!(User::factory() { email: "budi@example.com" }).await.unwrap();
    let unpaid = create!(order_of(&customer) { total_amount: 150_000i64 }).await.unwrap();
    let pending = create!(payment_of(&unpaid).qris() { gateway_payload: Some(json!({ "referenceNo": "DOKU-REF-1" })) })
        .await
        .unwrap();
    let gateway = fake_doku(json!({ "responseCode": "2005100", "latestTransactionStatus": "00" }));

    app.command("payments:check-pending")
        .await
        .assert_successful()
        .assert_error_output_contains("Settled 1 payment(s), expired 0.");

    app.assert_database_has("payments", json!({ "id": pending.id, "status": "paid" }))
        .await;
    app.assert_database_has("orders", json!({ "id": unpaid.id, "status": "paid" }))
        .await;
    gateway.assert_sent(|request| {
        let body = request.data();
        request.url().ends_with("/snap-adapter/b2b/v1.0/qr/qr-mpm-query")
            && body["originalReferenceNo"] == "DOKU-REF-1"
            && body["originalPartnerReferenceNo"] == pending.reference.as_str()
    });
    mail.assert_sent_where::<OrderPaidMail>(|sent| {
        sent.has_to("budi@example.com") && sent.mailable().number == unpaid.number
    });
}

#[laravel::test(app = doku_sandbox)]
async fn an_unpaid_payment_stays_pending_until_it_expires(app: Application) {
    let pending = create!(payment_of(&any_order().await).qris() {
        expires_at: Some(laravel::now().timestamp() + 30.minutes()),
    })
    .await
    .unwrap();
    let _gateway = fake_doku(json!({ "responseCode": "2005100", "latestTransactionStatus": "03" }));

    app.command("payments:check-pending").await.assert_successful();
    app.assert_database_has("payments", json!({ "id": pending.id, "status": "pending" }))
        .await;

    app.travel(31.minutes());
    app.command("payments:check-pending")
        .await
        .assert_error_output_contains("Settled 0 payment(s), expired 1.");
    app.assert_database_has("payments", json!({ "id": pending.id, "status": "expired" }))
        .await;
}

#[laravel::test(app = doku_sandbox)]
async fn an_expired_payment_is_checked_for_an_hour_after_its_expiry(app: Application) {
    let (customer, _) = customer().await;
    let now = laravel::now().timestamp();
    let late = create!(order_of(&customer).past_deadline() { total_amount: 150_000i64 })
        .await
        .unwrap();
    let recent = create!(payment_of(&late).qris() {
        status: PaymentStatus::Expired,
        expires_at: Some(now - 20.minutes()),
    })
    .await
    .unwrap();
    let old = create!(payment_of(&order_of(&customer).create().await.unwrap()).qris() {
        status: PaymentStatus::Expired,
        expires_at: Some(now - 61.minutes()),
    })
    .await
    .unwrap();
    let _gateway = fake_doku(json!({ "responseCode": "2005100", "latestTransactionStatus": "00" }));

    app.command("payments:check-pending")
        .await
        .assert_error_output_contains("Settled 1 payment(s), expired 0.");

    app.assert_database_has("payments", json!({ "id": recent.id, "status": "paid" }))
        .await;
    app.assert_database_has("orders", json!({ "id": late.id, "status": "paid" }))
        .await;
    app.assert_database_has("payments", json!({ "id": old.id, "status": "expired" }))
        .await;
}

#[laravel::test(app = doku_sandbox)]
async fn a_virtual_account_counts_as_paid_only_with_a_payment_request_id(app: Application) {
    let va =
        json!({ "partnerServiceId": "   19008", "customerNo": "0000000001", "virtualAccountNo": "   190080000000001" });
    let pending = create!(payment_of(&any_order().await) {
        gateway_payload: Some(json!({ "virtualAccountData": va })),
        created_at: laravel::now().timestamp() - 5.minutes(),
    })
    .await
    .unwrap();
    let with = |extra: Value| {
        let mut data = va.clone();
        data.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        json!({ "responseCode": "2002600", "virtualAccountData": data })
    };
    let gateway = client::fake()
        .prevent_stray_requests()
        .with(
            "*/authorization/v1/access-token/b2b",
            json!({ "responseCode": "2007300", "accessToken": "b2b-token" }),
        )
        .with(
            "*/orders/v1.0/transfer-va/status",
            client::sequence()
                .push(with(json!({ "paymentFlagReason": { "english": "Pending" } })))
                .push(with(
                    json!({ "paymentRequestId": "PRQ-9", "paymentFlagReason": { "english": "Success" } }),
                )),
        );

    app.command("payments:check-pending").await.assert_successful();
    app.assert_database_has("payments", json!({ "id": pending.id, "status": "pending" }))
        .await;
    gateway.assert_sent(|request| {
        request.url().ends_with("/orders/v1.0/transfer-va/status")
            && request.data()["virtualAccountNo"] == "   190080000000001"
    });

    app.command("payments:check-pending").await.assert_successful();
    app.assert_database_has("payments", json!({ "id": pending.id, "status": "paid" }))
        .await;
}

#[laravel::test(app = doku_sandbox)]
async fn the_status_check_skips_young_payments_and_survives_gateway_errors(app: Application) {
    let young = create!(payment_of(&any_order().await).qris() { created_at: laravel::now().timestamp() })
        .await
        .unwrap();
    let old = payment_of(&any_order().await).qris().create().await.unwrap();
    let gateway = fake_doku(json!({ "responseCode": "5005100", "responseMessage": "General Error" }));

    app.command("payments:check-pending").await.assert_successful();

    app.assert_database_has("payments", json!({ "id": young.id, "status": "pending" }))
        .await;
    app.assert_database_has("payments", json!({ "id": old.id, "status": "pending" }))
        .await;
    gateway.assert_sent(|request| request.data()["originalPartnerReferenceNo"] == old.reference.as_str());
    gateway.assert_not_sent(|request| request.data()["originalPartnerReferenceNo"] == young.reference.as_str());
}

#[laravel::test(app = doku_sandbox)]
async fn expiring_an_order_expires_its_pending_payments(app: Application) {
    let unpaid = any_order().await;
    let pending = payment_of(&unpaid).create().await.unwrap();

    app.travel(2.hours());
    app.command("orders:expire").await.assert_successful();

    app.assert_database_has("orders", json!({ "id": unpaid.id, "status": "expired" }))
        .await;
    app.assert_database_has("payments", json!({ "id": pending.id, "status": "expired" }))
        .await;
}
