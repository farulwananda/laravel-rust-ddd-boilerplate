use crate::modules::catalog::release_stock;
use crate::modules::order::OrderExpired;
use crate::shared::messaging::Subscriptions;

pub fn subscribe(messages: &mut Subscriptions) {
    messages.on(
        "catalog.release-stock-when-order-expired",
        release_stock_when_order_expired,
    );
}

async fn release_stock_when_order_expired(expired: OrderExpired) -> laravel::Result<()> {
    let quantities = expired
        .lines
        .iter()
        .map(|line| (line.product_id, line.quantity))
        .collect();

    release_stock(&quantities).await
}
