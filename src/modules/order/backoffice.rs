//! The Order module's backoffice channel: staff read every customer's orders.

use laravel::prelude::*;
use laravel::str::Ulid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::modules::auth::require_permission;
use crate::modules::order::PERMISSION_VIEW;
use crate::modules::order::domain::{Order, OrderItem, OrderStatus};
use crate::shared::api;

pub fn routes(route: &mut Router) {
    route.middleware(require_permission(PERMISSION_VIEW)).group(|route| {
        route.get("/orders", list_orders);
        route.get("/orders/{order}", show_order);
    });
}

#[derive(Serialize)]
struct ItemResource {
    product_id: Ulid,
    product_name: String,
    unit_price: i64,
    quantity: i64,
    subtotal: i64,
}

impl From<&OrderItem> for ItemResource {
    fn from(item: &OrderItem) -> Self {
        Self {
            product_id: item.product_public_id,
            product_name: item.product_name.clone(),
            unit_price: item.unit_price,
            quantity: item.quantity,
            subtotal: item.subtotal,
        }
    }
}

#[derive(Serialize)]
struct OrderResource {
    id: Ulid,
    number: String,
    user_id: Ulid,
    status: OrderStatus,
    total_amount: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    items_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    items: Option<Vec<ItemResource>>,
    expires_at: String,
    paid_at: Option<String>,
    created_at: String,
    updated_at: String,
}

impl OrderResource {
    fn new(order: &Order, items_count: Option<u64>, now: Timestamp) -> Self {
        Self {
            id: order.public_id,
            number: order.number.clone(),
            user_id: order.user_public_id,
            status: order.current_status(now),
            total_amount: order.total_amount,
            items_count,
            items: order
                .items
                .try_loaded()
                .map(|items| items.iter().map(ItemResource::from).collect()),
            expires_at: api::time(order.expires_at),
            paid_at: order.paid_at.map(api::time),
            created_at: api::time(order.created_at),
            updated_at: api::time(order.updated_at),
        }
    }
}

#[laravel::query]
pub struct OrderFilters {
    /// The status as customers see it.
    status: Option<OrderStatus>,
    user_id: Option<Ulid>,
    search: Option<String>,
}

async fn list_orders(Query(filters): Query<OrderFilters>, Query(page): Query<api::Page>) -> laravel::Result<Response> {
    let now = laravel::now().timestamp();
    let mut orders = Order::query().with_count(Order::items);
    if let Some(status) = filters.status {
        orders = orders.filter(Order::with_current_status(status, now));
    }
    if let Some(user_id) = filters.user_id {
        orders = orders.filter(Order::user_public_id.eq(user_id));
    }
    if let Some(search) = &filters.search {
        orders = orders.filter(Order::number.contains(search));
    }

    let found = orders.order_by(Order::id.desc()).paginate(page.size()).await?;
    let data: Vec<OrderResource> = found
        .items()
        .iter()
        .map(|order| OrderResource::new(order, Some(order.items.count()), now))
        .collect();

    Ok(api::paginated(&found, data))
}

async fn show_order(Params(order): Params<Ulid>) -> laravel::Result<Response> {
    let found = Order::query()
        .with(Order::items_in_order())
        .filter(Order::public_id.eq(order))
        .first()
        .await?
        .or_abort(404)?;

    Ok(api::ok(OrderResource::new(&found, None, laravel::now().timestamp())))
}
