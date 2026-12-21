//! The public surface of the Order module: its permission, its messages, and what the Payment module may read about
//! an order. The rest of its implementation lives in the submodules.

pub mod application;
pub mod backoffice;
pub mod client;
pub mod console;
pub mod domain;

use laravel::prelude::*;
use laravel::str::Ulid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::shared::messaging::Message;
use domain::Order;

pub const PERMISSION_VIEW: &str = "orders.view";
/// Every permission of this module; the Auth module's roles grant them.
pub const PERMISSIONS: &[&str] = &[PERMISSION_VIEW];

/// An order has been paid.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderPaid {
    /// The order's public id.
    pub order_id: Ulid,
}

impl Message for OrderPaid {
    const NAME: &'static str = "order.paid.v1";
}

/// An unpaid order passed its deadline. Carries its lines, so Catalog can put the stock back without reading Order's
/// tables.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderExpired {
    /// The order's public id.
    pub order_id: Ulid,
    /// One line per product.
    pub lines: Vec<ExpiredLine>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpiredLine {
    /// The product's public id.
    pub product_id: Ulid,
    pub quantity: i64,
}

impl Message for OrderExpired {
    const NAME: &'static str = "order.expired.v1";
}

/// What the Payment module needs to charge an order.
#[derive(Clone, Debug)]
pub struct PayableOrder {
    pub id: u64,
    pub public_id: Ulid,
    pub number: String,
    pub amount: i64,
    pub expires_at: Timestamp,
}

/// The order cannot be paid (any more). Its message is safe to show the customer. It comes wrapped in a 422
/// [`laravel::Error`]; find it with `error.downcast_ref::<NotPayable>()`.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct NotPayable {
    pub message: String,
}

impl NotPayable {
    fn error(message: String) -> laravel::Error {
        laravel::Error::new(StatusCode::UNPROCESSABLE_ENTITY, Self { message })
    }
}

/// The customer's order with `public_id` if it may still be paid, or [`NotPayable`].
pub async fn payable_order_for(public_id: Ulid, customer_id: u64) -> laravel::Result<PayableOrder> {
    let Some(found) = Order::query()
        .filter(Order::public_id.eq(public_id) & Order::user_id.eq(customer_id))
        .first()
        .await?
    else {
        return Err(NotPayable::error("Pesanan tidak ditemukan.".into()));
    };

    let now = laravel::now().timestamp();
    if !found.is_payable(now) {
        return Err(NotPayable::error(format!(
            "Pesanan {} sudah {} dan tidak bisa dibayar.",
            found.number,
            found.current_status(now).label()
        )));
    }

    Ok(PayableOrder {
        id: found.id,
        public_id: found.public_id,
        number: found.number,
        amount: found.total_amount,
        expires_at: found.expires_at,
    })
}
