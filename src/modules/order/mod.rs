//! The public surface of the Order module: its permission, its events, and what the Payment module may read and do
//! with an order. The rest of its implementation lives in the submodules.

pub mod application;
pub mod backoffice;
pub mod client;
pub mod console;
pub mod domain;

use laravel::db;
use laravel::event::Event;
use laravel::prelude::*;
use laravel::queue::Queueable;
use laravel::str::Ulid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use domain::{Order, OrderStatus};

pub const PERMISSION_VIEW: &str = "orders.view";
/// Every permission of this module; the Auth module's roles grant them.
pub const PERMISSIONS: &[&str] = &[PERMISSION_VIEW];

#[derive(Clone, Debug, Serialize, Deserialize, Event, Queueable)]
pub struct OrderPaid {
    pub order_id: u64,
}

/// Dispatched when an unpaid order ran out of time and its stock went back to the catalog.
#[derive(Clone, Debug, Serialize, Deserialize, Event, Queueable)]
pub struct OrderExpired {
    pub order_id: u64,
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

/// Marks the order paid and dispatches [`OrderPaid`]. It is idempotent: a paid order is left as it is. An expired
/// order is still marked paid, since the customer has paid, but its stock was already released, so it is logged for
/// staff to check.
pub async fn mark_paid(order_id: u64) -> laravel::Result<()> {
    db::transaction(async |_| {
        let mut found = Order::query().lock_for_update().find_or_fail(order_id).await?;
        if found.status == OrderStatus::Paid {
            return Ok(());
        }
        if found.status == OrderStatus::Expired {
            tracing::warn!(order = %found.number, "Order paid after it expired; its stock was already released.");
        }

        found
            .update()
            .status(OrderStatus::Paid)
            .paid_at(laravel::now().timestamp())
            .await?;
        OrderPaid { order_id: found.id }.dispatch().await
    })
    .await
}
