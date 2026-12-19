use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::Value;

use super::Bank;

pub struct VirtualAccountRequest<'a> {
    pub reference: &'a str,
    pub amount: i64,
    pub bank: Bank,
    pub customer_number: &'a str,
    pub customer_name: &'a str,
    pub customer_email: &'a str,
    pub expires_at: Timestamp,
}

pub struct QrisRequest<'a> {
    pub reference: &'a str,
    pub amount: i64,
    pub expires_at: Timestamp,
}

/// What the customer needs to pay: a virtual account number or a QRIS payload.
pub struct Instruction {
    pub virtual_account_number: Option<String>,
    pub qr_content: Option<String>,
    pub expires_at: Timestamp,
    /// The raw gateway response, kept for support and audits.
    pub payload: Value,
}

/// The gateway refused a request or could not be reached. Its message is for logs, not customers. It comes wrapped
/// in a 502 [`laravel::Error`]; find it with `error.is::<GatewayError>()`.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct GatewayError {
    pub message: String,
}

impl GatewayError {
    pub fn error(message: impl Into<String>) -> laravel::Error {
        laravel::Error::new(
            StatusCode::BAD_GATEWAY,
            Self {
                message: message.into(),
            },
        )
    }
}
