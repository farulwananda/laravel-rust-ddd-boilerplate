//! The Payment module's webhook channel: payment notifications from DOKU. They carry DOKU's own signature instead
//! of the app key, and answer in DOKU's SNAP format instead of the API envelope.

use laravel::prelude::*;
use serde::Deserialize;
use serde_json::json;

use crate::modules::payment::application;
use crate::modules::payment::doku::{Doku, NotificationHeaders};

pub fn routes(route: &mut Router) {
    route.post("/doku/virtual-account/notification", doku_virtual_account_notification);
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VaNotification {
    #[serde(default)]
    partner_service_id: String,
    #[serde(default)]
    customer_no: String,
    #[serde(default)]
    virtual_account_no: String,
    #[serde(default)]
    virtual_account_name: String,
    trx_id: String,
    #[serde(default)]
    payment_request_id: String,
    paid_amount: PaidAmount,
}

/// DOKU sends the paid amount as text, such as `"150000.00"`.
#[derive(Deserialize)]
struct PaidAmount {
    value: String,
    #[serde(default)]
    currency: String,
}

fn snap(status: StatusCode, code: &str, message: &str) -> Response {
    Json(json!({ "responseCode": code, "responseMessage": message })).with_status(status)
}

/// Settles a virtual account payment. Register this URL in the DOKU dashboard.
///
/// See <https://developers.doku.com/accept-payments/direct-api/snap/integration-guide/virtual-account/bca-virtual-account>.
async fn doku_virtual_account_notification(mut request: Request) -> laravel::Result<Response> {
    request.load_input().await?;
    let body = request.content().map(|body| body.to_vec()).unwrap_or_default();
    let headers = NotificationHeaders {
        authorization: request.header("authorization"),
        timestamp: request.header("x-timestamp"),
        signature: request.header("x-signature"),
    };
    if !Doku::from_config().valid_notification_signature(request.method().as_str(), request.path(), &headers, &body) {
        return Ok(snap(StatusCode::UNAUTHORIZED, "4012500", "Unauthorized. Signature"));
    }

    let Some((notification, paid_amount)) = decode(&body) else {
        laravel::report(laravel::Error::msg(
            "a DOKU virtual account notification could not be decoded",
        ));
        return Ok(snap(StatusCode::BAD_REQUEST, "4002501", "Invalid Field Format"));
    };
    if application::settle(&notification.trx_id, paid_amount).await?.is_none() {
        return Ok(snap(StatusCode::NOT_FOUND, "4042512", "Invalid Bill/Virtual Account"));
    }

    Ok(Json(json!({
        "responseCode": "2002500",
        "responseMessage": "Success",
        "virtualAccountData": {
            "partnerServiceId": notification.partner_service_id,
            "customerNo": notification.customer_no,
            "virtualAccountNo": notification.virtual_account_no,
            "virtualAccountName": notification.virtual_account_name,
            "paymentRequestId": notification.payment_request_id,
            "paidAmount": { "value": notification.paid_amount.value, "currency": notification.paid_amount.currency },
        },
    }))
    .into_response())
}

/// Reads a notification and its paid amount in whole rupiah.
fn decode(body: &[u8]) -> Option<(VaNotification, i64)> {
    let notification: VaNotification = serde_json::from_slice(body).ok()?;
    let value: f64 = notification.paid_amount.value.trim().parse().ok()?;
    #[allow(clippy::cast_possible_truncation, reason = "rupiah amounts are far below i64::MAX")]
    let paid = value.round() as i64;

    Some((notification, paid))
}
