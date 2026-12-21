use std::collections::BTreeMap;

use laravel::db;
use laravel::prelude::*;
use laravel::str::Ulid;
use laravel::stream::TryStreamExt;

use super::OrderSettings;
use crate::modules::order::domain::{Order, OrderStatus};
use crate::modules::order::{ExpiredLine, OrderExpired, OrderPaid};
use crate::shared::messaging;

/// Expires every pending order whose deadline (plus the grace period) has passed and records [`OrderExpired`] for
/// each, which tells Catalog to put the stock back and Payment to expire the order's payments. Returns how many
/// orders it expired.
pub async fn expire_orders() -> laravel::Result<u64> {
    let config = laravel::config();
    let grace = config.section::<OrderSettings>().expiry_grace_minutes;
    let cutoff = laravel::now().timestamp() - grace.minutes();

    let mut pages = Order::query()
        .filter(Order::status.eq(OrderStatus::Pending) & Order::expires_at.le(cutoff))
        .chunk_by_id(100);
    let mut expired = 0;
    while let Some(orders) = pages.try_next().await? {
        for candidate in orders {
            if expire(candidate.id).await? {
                expired += 1;
            }
        }
    }

    Ok(expired)
}

/// Expires one order unless a payment got to it first.
async fn expire(order_id: u64) -> laravel::Result<bool> {
    db::transaction(async |_| {
        let mut found = Order::query()
            .with(Order::items)
            .lock_for_update()
            .find_or_fail(order_id)
            .await?;
        if found.status != OrderStatus::Pending {
            return Ok(false);
        }
        found.update().status(OrderStatus::Expired).await?;

        let mut quantities = BTreeMap::new();
        for item in found.items.iter() {
            *quantities.entry(item.product_public_id).or_insert(0) += item.quantity;
        }
        messaging::record(&OrderExpired {
            order_id: found.public_id,
            lines: quantities
                .into_iter()
                .map(|(product_id, quantity)| ExpiredLine { product_id, quantity })
                .collect(),
        })
        .await?;

        Ok(true)
    })
    .await
}

/// Marks the order with `public_id` paid and records [`OrderPaid`]. It is idempotent: a paid order is left as it is.
/// An expired order is still marked paid, since the customer has paid, but its stock was already released, so it is
/// logged for staff to check.
pub async fn mark_paid(public_id: Ulid) -> laravel::Result<()> {
    db::transaction(async |_| {
        let mut found = Order::query()
            .filter(Order::public_id.eq(public_id))
            .lock_for_update()
            .first_or_fail()
            .await?;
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
        messaging::record(&OrderPaid {
            order_id: found.public_id,
        })
        .await
    })
    .await
}
