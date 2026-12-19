//! The Order module's client channel: a customer places and reads their own orders.

use laravel::auth::Authenticate;
use laravel::prelude::*;
use laravel::str::Ulid;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;

use crate::modules::auth::AccessTokens;
use crate::modules::catalog::ProductUnavailable;
use crate::modules::order::application::{self, Line};
use crate::modules::order::domain::{Order, OrderItem, OrderStatus};
use crate::shared::{actor, api};

pub fn routes(route: &mut Router) {
    route.middleware(Authenticate::via::<AccessTokens>()).group(|route| {
        route.get("/orders", list_orders);
        route.get("/orders/{order}", show_order);
        route.post("/orders", place_order).middleware(api::idempotency);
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
    status: OrderStatus,
    total_amount: i64,
    paid_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    items: Option<Vec<ItemResource>>,
    expires_at: String,
    created_at: String,
}

impl OrderResource {
    fn new(order: &Order, now: Timestamp) -> Self {
        Self {
            id: order.public_id,
            number: order.number.clone(),
            status: order.current_status(now),
            total_amount: order.total_amount,
            paid_at: order.paid_at.map(api::time),
            items: order
                .items
                .try_loaded()
                .map(|items| items.iter().map(ItemResource::from).collect()),
            expires_at: api::time(order.expires_at),
            created_at: api::time(order.created_at),
        }
    }
}

async fn list_orders(Query(page): Query<api::Page>) -> laravel::Result<Response> {
    let customer_id = actor::user_id().or_abort(401)?;
    let found = Order::query()
        .filter(Order::user_id.eq(customer_id))
        .order_by(Order::id.desc())
        .paginate(page.size())
        .await?;
    let now = laravel::now().timestamp();
    let data: Vec<OrderResource> = found
        .items()
        .iter()
        .map(|order| OrderResource::new(order, now))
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
    if Some(found.user_id) != actor::user_id() {
        laravel::abort!(403);
    }

    Ok(api::ok(OrderResource::new(&found, laravel::now().timestamp())))
}

#[laravel::input]
#[validate(authenticated)]
pub struct PlaceOrderForm {
    #[validate(required, min_items(1), max_items(50), label = "item pesanan")]
    items: Vec<OrderLine>,
}

#[laravel::input]
pub struct OrderLine {
    #[validate(required, label = "produk")]
    product_id: Ulid,
    #[validate(required, min_value(1), max_value(1000), label = "jumlah")]
    quantity: i64,
}

async fn place_order(Valid(form): Valid<PlaceOrderForm>) -> laravel::Result<Response> {
    let lines: Vec<Line> = form
        .items
        .iter()
        .map(|item| Line {
            product_id: item.product_id,
            quantity: item.quantity,
        })
        .collect();

    let customer_id = actor::user_id().or_abort(401)?;
    let placed = match application::place_order(customer_id, &lines).await {
        Err(error) => match error.downcast_ref::<ProductUnavailable>() {
            Some(unavailable) => invalid!("items" => unavailable.message.clone()),
            None => return Err(error),
        },
        Ok(placed) => placed,
    };

    Ok(api::created(
        "Pesanan berhasil dibuat.",
        OrderResource::new(&placed, laravel::now().timestamp()),
    ))
}
