use std::collections::BTreeMap;

use laravel::db;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Ulid;

use super::OrderSettings;
use crate::modules::order::domain::{self, Order, OrderItem, OrderStatus};
use crate::modules::{auth, catalog};

pub struct Line {
    pub product_id: Ulid,
    pub quantity: i64,
}

/// Reserves stock, then creates a pending order with price snapshots. Lines for the same product are merged, in the
/// order they were first sent. Catalog reserves in its own transaction (no transaction spans two modules), so an order
/// that cannot be created gives the stock back. Fails with [`catalog::ProductUnavailable`] when a product cannot be
/// ordered.
pub async fn place_order(customer_id: u64, lines: &[Line]) -> laravel::Result<Order> {
    let mut quantities = BTreeMap::new();
    let mut product_ids = Vec::new();
    for line in lines {
        if !quantities.contains_key(&line.product_id) {
            product_ids.push(line.product_id);
        }
        *quantities.entry(line.product_id).or_insert(0) += line.quantity;
    }

    let customer = auth::find_customer(customer_id).await?;
    let products = catalog::reserve_stock(&quantities).await?;

    match create_pending(&customer, &product_ids, &quantities, &products).await {
        Ok(order) => Ok(order),
        Err(error) => {
            catalog::release_stock(&quantities).await?;
            Err(error)
        }
    }
}

async fn create_pending(
    customer: &auth::Customer,
    product_ids: &[Ulid],
    quantities: &BTreeMap<Ulid, i64>,
    products: &BTreeMap<Ulid, catalog::ProductSnapshot>,
) -> laravel::Result<Order> {
    let config = laravel::config();
    let window = config.section::<OrderSettings>().payment_window_minutes();

    db::transaction(async |_| {
        let now = laravel::now().timestamp();
        let lines: Vec<_> = product_ids
            .iter()
            .map(|id| {
                let product = &products[id];
                let quantity = quantities[id];
                (product, quantity, product.price * quantity)
            })
            .collect();
        let mut order = create!(Order {
            user_id: customer.id,
            user_public_id: customer.public_id,
            number: domain::new_number(now),
            status: OrderStatus::Pending,
            total_amount: lines.iter().map(|(_, _, subtotal)| subtotal).sum::<i64>(),
            expires_at: now + window.minutes(),
        })
        .await?;

        for (product, quantity, subtotal) in lines {
            create!(OrderItem {
                order_id: order.id,
                product_id: Some(product.id),
                product_public_id: product.public_id,
                product_name: product.name.clone(),
                unit_price: product.price,
                quantity,
                subtotal,
            })
            .await?;
        }
        order.load(Order::items_in_order()).await?;

        Ok(order)
    })
    .await
}
