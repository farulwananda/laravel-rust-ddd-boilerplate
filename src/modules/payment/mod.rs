//! The public surface of the Payment module: its permission and its message. It charges orders through DOKU (virtual accounts and
//! QRIS) and settles them from DOKU's notifications or a status check. The implementation lives in the submodules.

pub mod application;
pub mod backoffice;
pub mod client;
pub mod console;
pub mod doku;
pub mod domain;
pub mod webhooks;

use laravel::str::Ulid;
use serde::{Deserialize, Serialize};

use crate::shared::messaging::Message;

pub const PERMISSION_VIEW: &str = "payments.view";
/// Every permission of this module; the Auth module's roles grant them.
pub const PERMISSIONS: &[&str] = &[PERMISSION_VIEW];

/// The gateway took the money for an order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentSucceeded {
    /// The order's public id.
    pub order_id: Ulid,
    /// The payment's public id.
    pub payment_id: Ulid,
}

impl Message for PaymentSucceeded {
    const NAME: &'static str = "payment.succeeded.v1";
}
