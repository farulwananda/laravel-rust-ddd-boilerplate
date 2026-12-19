use std::collections::BTreeMap;

use laravel::db;
use laravel::prelude::*;
use laravel::stream::TryStreamExt;

use super::OrderSettings;
use crate::modules::catalog;
use crate::modules::order::OrderExpired;
use crate::modules::order::domain::{Order, OrderStatus};

/// Expires every pending order whose deadline (plus the grace period) has passed, puts its stock back, and
/// dispatches [`OrderExpired`] for each. Returns how many orders it expired.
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
        catalog::release_stock(&quantities).await?;
        OrderExpired { order_id: found.id }.dispatch().await?;

        Ok(true)
    })
    .await
}
