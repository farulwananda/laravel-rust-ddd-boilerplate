//! The payment gateway: DOKU's Direct API over SNAP (the Bank Indonesia standard).
//!
//! See <https://developers.doku.com/accept-payments/direct-api/snap/integration-guide/virtual-account> and
//! <https://developers.doku.com/accept-payments/direct-api/snap/integration-guide/qris>.

mod signature;

use laravel::cache;
use laravel::config::Section;
use laravel::http::client;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::modules::payment::domain::{
    Bank, GatewayError, Instruction, Payment, PaymentMethod, QrisRequest, VirtualAccountRequest,
};
use signature::{access_token_signature, minify, parse_private_key, transaction_signature};

const TOKEN_PATH: &str = "/authorization/v1/access-token/b2b";
const TOKEN_CACHE_KEY: &str = "doku:b2b-access-token";
const CREATE_VA_PATH: &str = "/virtual-accounts/bi-snap-va/v1.1/transfer-va/create-va";
const GENERATE_QRIS_PATH: &str = "/snap-adapter/b2b/v1.0/qr/qr-mpm-generate";
const CHECK_VA_PATH: &str = "/orders/v1.0/transfer-va/status";
const QUERY_QRIS_PATH: &str = "/snap-adapter/b2b/v1.0/qr/qr-mpm-query";
/// The SNAP `latestTransactionStatus` of a successful transaction.
const TRANSACTION_SUCCESS: &str = "00";

/// The DOKU credentials.
#[derive(Debug, Clone, Section)]
pub struct DokuSettings {
    #[env("DOKU_BASE_URL", default = "https://api-sandbox.doku.com")]
    pub base_url: String,
    #[env("DOKU_CLIENT_ID", default = "")]
    pub client_id: String,
    #[env("DOKU_CLIENT_SECRET", default = "")]
    pub client_secret: String,
    /// The PEM private key, or the path of a PEM file.
    #[env("DOKU_PRIVATE_KEY_PATH", default = "")]
    pub private_key: String,
    #[env("DOKU_PRIVATE_KEY_PASSPHRASE", default = "")]
    pub private_key_passphrase: String,
    #[env("DOKU_VA_BCA_PARTNER_SERVICE_ID", default = "")]
    pub va_bca_partner_service_id: String,
    #[env("DOKU_VA_BRI_PARTNER_SERVICE_ID", default = "")]
    pub va_bri_partner_service_id: String,
    #[env("DOKU_VA_MANDIRI_PARTNER_SERVICE_ID", default = "")]
    pub va_mandiri_partner_service_id: String,
    #[env("DOKU_VA_BNI_PARTNER_SERVICE_ID", default = "")]
    pub va_bni_partner_service_id: String,
    #[env("DOKU_QRIS_MERCHANT_ID", default = "")]
    pub qris_merchant_id: String,
    #[env("DOKU_QRIS_TERMINAL_ID", default = "")]
    pub qris_terminal_id: String,
    #[env("DOKU_QRIS_POSTAL_CODE", default = "")]
    pub qris_postal_code: String,
}

/// The headers DOKU signs a notification with.
pub struct NotificationHeaders<'a> {
    pub authorization: Option<&'a str>,
    pub timestamp: Option<&'a str>,
    pub signature: Option<&'a str>,
}

pub struct Doku {
    settings: DokuSettings,
}

impl Doku {
    /// The gateway with the credentials from the environment.
    pub fn from_config() -> Self {
        let config = laravel::config();

        Self {
            settings: config.section::<DokuSettings>().clone(),
        }
    }

    fn partner_service_id(&self, bank: Bank) -> &str {
        match bank {
            Bank::Bca => &self.settings.va_bca_partner_service_id,
            Bank::Bri => &self.settings.va_bri_partner_service_id,
            Bank::Mandiri => &self.settings.va_mandiri_partner_service_id,
            Bank::Bni => &self.settings.va_bni_partner_service_id,
        }
    }

    pub async fn create_virtual_account(&self, request: &VirtualAccountRequest<'_>) -> laravel::Result<Instruction> {
        let service_id = self.partner_service_id(request.bank);
        if service_id.is_empty() {
            return Err(GatewayError::error(format!(
                "DOKU partner service id for {:?} is not configured.",
                request.bank
            )));
        }
        let partner_service_id = format!("{service_id:>8}");
        let name: String = request.customer_name.chars().take(255).collect();

        let response = self
            .transaction(
                CREATE_VA_PATH,
                json!({
                    "partnerServiceId": partner_service_id,
                    "customerNo": request.customer_number,
                    "virtualAccountNo": format!("{partner_service_id}{}", request.customer_number),
                    "virtualAccountName": name,
                    "virtualAccountEmail": request.customer_email,
                    "trxId": request.reference,
                    "totalAmount": amount(request.amount),
                    "additionalInfo": {
                        "channel": channel(request.bank),
                        "virtualAccountConfig": { "reusableStatus": false },
                    },
                    "virtualAccountTrxType": "C",
                    "expiredDate": timestamp(request.expires_at),
                }),
            )
            .await?;

        let data = &response["virtualAccountData"];
        let number = text(&data["virtualAccountNo"]).trim().to_owned();
        if number.is_empty() {
            return Err(GatewayError::error("DOKU returned no virtual account number."));
        }
        let expires_at = text(&data["expiredDate"])
            .parse::<Timestamp>()
            .unwrap_or(request.expires_at);

        Ok(Instruction {
            virtual_account_number: Some(number),
            qr_content: None,
            expires_at,
            payload: response,
        })
    }

    pub async fn create_qris(&self, request: &QrisRequest<'_>) -> laravel::Result<Instruction> {
        let response = self
            .transaction(
                GENERATE_QRIS_PATH,
                json!({
                    "partnerReferenceNo": request.reference,
                    "amount": amount(request.amount),
                    "merchantId": self.settings.qris_merchant_id,
                    "terminalId": self.settings.qris_terminal_id,
                    "validityPeriod": timestamp(request.expires_at),
                    "additionalInfo": { "postalCode": self.settings.qris_postal_code, "feeType": "1" },
                }),
            )
            .await?;

        let content = text(&response["qrContent"]);
        if content.is_empty() {
            return Err(GatewayError::error("DOKU returned no QRIS content."));
        }

        Ok(Instruction {
            virtual_account_number: None,
            qr_content: Some(content),
            expires_at: request.expires_at,
            payload: response,
        })
    }

    /// Asks DOKU about a payment whose notification may have been lost. QRIS: `latestTransactionStatus` "00" is
    /// paid. VA: DOKU documents only unpaid answers (`paymentFlagReason.english` "Pending"); `paymentRequestId` is
    /// "mandatory if payment happened", so a VA counts as paid only with that id and a reason other than Pending.
    /// Confirm against a paid sandbox VA before relying on it.
    ///
    /// See <https://developers.doku.com/get-started-with-doku-api/check-status-api/snap>.
    pub async fn has_been_paid(&self, payment: &Payment) -> laravel::Result<bool> {
        let created = payment.gateway_payload.clone().unwrap_or(Value::Null);

        if payment.method == PaymentMethod::Qris {
            let reference = text(&created["referenceNo"]);
            if reference.is_empty() {
                return Err(GatewayError::error(format!(
                    "Payment {} has no DOKU QRIS reference.",
                    payment.reference
                )));
            }
            let response = self
                .transaction(
                    QUERY_QRIS_PATH,
                    json!({
                        "originalReferenceNo": reference,
                        "originalPartnerReferenceNo": payment.reference,
                        "serviceCode": "47",
                        "merchantId": self.settings.qris_merchant_id,
                    }),
                )
                .await?;

            return Ok(text(&response["latestTransactionStatus"]) == TRANSACTION_SUCCESS);
        }

        let va = &created["virtualAccountData"];
        if !va.is_object() {
            return Err(GatewayError::error(format!(
                "Payment {} has no DOKU virtual account data.",
                payment.reference
            )));
        }
        let response = self
            .transaction(
                CHECK_VA_PATH,
                json!({
                    "partnerServiceId": text(&va["partnerServiceId"]),
                    "customerNo": text(&va["customerNo"]),
                    "virtualAccountNo": text(&va["virtualAccountNo"]),
                    "additionalInfo": {},
                }),
            )
            .await?;

        let data = &response["virtualAccountData"];
        let reason = Some(text(&data["paymentFlagReason"]["english"]))
            .filter(|reason| !reason.is_empty())
            .unwrap_or_else(|| "Pending".into());

        Ok(!text(&data["paymentRequestId"]).is_empty() && !reason.eq_ignore_ascii_case("pending"))
    }

    /// Checks the `X-SIGNATURE` of a notification against the body as sent and, minified, as DOKU may have signed
    /// it.
    pub fn valid_notification_signature(
        &self,
        method: &str,
        path: &str,
        headers: &NotificationHeaders<'_>,
        body: &[u8],
    ) -> bool {
        let (Some(signature), Some(stamp)) = (headers.signature, headers.timestamp) else {
            return false;
        };
        let Ok(decoded) = serde_json::from_slice::<Value>(body) else {
            return false;
        };
        if self.settings.client_secret.is_empty() {
            return false;
        }
        let authorization = headers.authorization.unwrap_or_default().trim();
        let access_token = authorization
            .get(..7)
            .filter(|scheme| scheme.eq_ignore_ascii_case("bearer "))
            .map_or(authorization, |_| authorization[7..].trim());

        [body.to_vec(), minify(&decoded)].iter().any(|candidate| {
            let expected = transaction_signature(
                method,
                path,
                access_token,
                candidate,
                stamp,
                &self.settings.client_secret,
            );
            subtle::ConstantTimeEq::ct_eq(expected.as_bytes(), signature.as_bytes()).into()
        })
    }

    async fn transaction(&self, path: &str, body: Value) -> laravel::Result<Value> {
        let access_token = self.access_token().await?;
        let now = laravel::now().timestamp();
        let stamp = timestamp(now);
        let payload = minify(&body);
        let signature = transaction_signature(
            "POST",
            path,
            &access_token,
            &payload,
            &stamp,
            &self.settings.client_secret,
        );
        let external_id = format!("{}{}", wib(now, "%Y%m%d%H%M%S"), rand::random_range(100_000..1_000_000));

        let response = self
            .send(
                path,
                payload,
                vec![
                    ("Authorization", format!("Bearer {access_token}")),
                    ("X-TIMESTAMP", stamp),
                    ("X-SIGNATURE", signature),
                    ("X-PARTNER-ID", self.settings.client_id.clone()),
                    ("X-EXTERNAL-ID", external_id),
                    ("CHANNEL-ID", "H2H".into()),
                ],
            )
            .await?;
        if !text(&response["responseCode"]).starts_with("200") {
            return Err(GatewayError::error(format!(
                "DOKU rejected the request: {}",
                text(&response["responseMessage"])
            )));
        }

        Ok(response)
    }

    /// The B2B access token, cached until a minute before the `expiresIn` DOKU gives it.
    async fn access_token(&self) -> laravel::Result<String> {
        if let Ok(Some(cached)) = cache::get::<String>(TOKEN_CACHE_KEY).await
            && !cached.is_empty()
        {
            return Ok(cached);
        }

        let key = parse_private_key(&self.settings.private_key, &self.settings.private_key_passphrase)
            .map_err(GatewayError::error)?;
        let stamp = timestamp(laravel::now().timestamp());
        let signature = access_token_signature(&self.settings.client_id, &stamp, &key);

        let response = self
            .send(
                TOKEN_PATH,
                minify(&json!({ "grantType": "client_credentials" })),
                vec![
                    ("X-CLIENT-KEY", self.settings.client_id.clone()),
                    ("X-TIMESTAMP", stamp),
                    ("X-SIGNATURE", signature),
                ],
            )
            .await?;
        let token = text(&response["accessToken"]);
        if token.is_empty() {
            return Err(GatewayError::error(format!(
                "DOKU returned no access token: {}",
                text(&response["responseMessage"])
            )));
        }

        let expires_in = text(&response["expiresIn"]).parse::<i64>().unwrap_or(900);
        if expires_in > 60 {
            let _ = cache::put(TOKEN_CACHE_KEY, &token, (expires_in - 60).seconds()).await;
        }

        Ok(token)
    }

    async fn send(&self, path: &str, payload: Vec<u8>, headers: Vec<(&str, String)>) -> laravel::Result<Value> {
        let response = client::base_url(&self.settings.base_url)
            .accept_json()
            .timeout(30.seconds())
            .headers(headers)
            .body(payload, "application/json")
            .post(path)
            .await
            .map_err(|_| GatewayError::error("DOKU is unreachable."))?;

        response.json::<Value>().map_err(|_| {
            GatewayError::error(format!(
                "DOKU answered with something other than JSON: {}",
                response.text()
            ))
        })
    }
}

fn channel(bank: Bank) -> &'static str {
    match bank {
        Bank::Bca => "VIRTUAL_ACCOUNT_BCA",
        Bank::Bri => "VIRTUAL_ACCOUNT_BRI",
        Bank::Mandiri => "VIRTUAL_ACCOUNT_BANK_MANDIRI",
        Bank::Bni => "VIRTUAL_ACCOUNT_BNI",
    }
}

fn amount(rupiah: i64) -> Value {
    json!({ "value": format!("{rupiah}.00"), "currency": "IDR" })
}

/// A moment in Western Indonesia Time, the zone of DOKU's timestamps, as `2026-12-19T14:05:00+07:00`.
fn timestamp(moment: Timestamp) -> String {
    wib(moment, "%Y-%m-%dT%H:%M:%S%:z")
}

fn wib(moment: Timestamp, format: &str) -> String {
    moment.in_tz("Asia/Jakarta").map_or_else(
        |_| moment.strftime(format).to_string(),
        |local| local.strftime(format).to_string(),
    )
}

/// A JSON value as text; DOKU sends codes as strings, but a number is read too.
fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}
