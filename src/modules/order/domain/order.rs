use laravel::db::Condition;
use laravel::model::{Draft, Eager, Faker, HasMany, Hooks, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Ulid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::shared::public_id;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum OrderStatus {
    Pending,
    Paid,
    Expired,
}

impl OrderStatus {
    pub fn label(self) -> &'static str {
        match self {
            OrderStatus::Pending => "menunggu pembayaran",
            OrderStatus::Paid => "dibayar",
            OrderStatus::Expired => "kedaluwarsa",
        }
    }
}

#[model(hooks, route_key = "public_id")]
pub struct Order {
    pub id: u64,
    pub public_id: Ulid,
    pub user_id: u64,
    /// The customer's public id, copied on create so the API can show it without reading the Auth module.
    pub user_public_id: Ulid,
    pub number: String,
    pub status: OrderStatus,
    pub total_amount: i64,
    /// Pay by this time, or the order expires and its stock goes back (`orders:expire`).
    pub expires_at: Timestamp,
    pub paid_at: Option<Timestamp>,
    #[has_many]
    pub items: HasMany<OrderItem>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct OrderItem {
    pub id: u64,
    pub order_id: u64,
    /// Empty once the product is deleted; the line keeps its name and price snapshot.
    pub product_id: Option<u64>,
    pub product_public_id: Ulid,
    pub product_name: String,
    pub unit_price: i64,
    pub quantity: i64,
    pub subtotal: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A new order number, such as `ORD261219K3QZ8M`.
pub fn new_number(now: Timestamp) -> String {
    format!(
        "ORD{}{}",
        now.strftime("%y%m%d"),
        laravel::str::random(6).to_uppercase()
    )
}

impl Order {
    /// Eager-loads the items in the order the customer placed them.
    pub fn items_in_order() -> Eager<Order, OrderItem> {
        Order::items.query(|items| items.order_by(OrderItem::id.asc()))
    }

    /// The stored status, except that a pending order past its deadline is already expired: `orders:expire` only
    /// records it after a grace period, for late payment notifications.
    pub fn current_status(&self, now: Timestamp) -> OrderStatus {
        if self.status == OrderStatus::Pending && self.expires_at <= now {
            OrderStatus::Expired
        } else {
            self.status
        }
    }

    pub fn is_payable(&self, now: Timestamp) -> bool {
        self.current_status(now) == OrderStatus::Pending
    }

    /// The orders whose [`Order::current_status`] is `status`.
    pub fn with_current_status(status: OrderStatus, now: Timestamp) -> Condition {
        let pending = Order::status.eq(OrderStatus::Pending);
        match status {
            OrderStatus::Pending => pending & Order::expires_at.gt(now),
            OrderStatus::Expired => Order::status.eq(OrderStatus::Expired) | (pending & Order::expires_at.le(now)),
            OrderStatus::Paid => Order::status.eq(OrderStatus::Paid),
        }
    }
}

impl Hooks for Order {
    async fn creating(draft: &mut Draft<Self>) -> laravel::Result<()> {
        public_id::assign(draft, Order::public_id);

        Ok(())
    }
}

/// Orders need a customer: `Order::factory().for_customer(user.id, user.public_id)`.
#[factory(Order)]
pub struct OrderFactory;

impl OrderFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Order> {
        let now = laravel::now().timestamp();

        create!(Order {
            number: new_number(now),
            status: OrderStatus::Pending,
            total_amount: fake.number(10..=500i64) * 1000,
            expires_at: now + 1.hour(),
        })
    }

    /// Pending orders of the customer, due in an hour.
    pub fn for_customer(self, user_id: u64, user_public_id: Ulid) -> Self {
        self.state(move |order, _| order.user_id(user_id).user_public_id(user_public_id))
    }

    pub fn paid(self) -> Self {
        self.state(|order, _| order.status(OrderStatus::Paid).paid_at(laravel::now().timestamp()))
    }

    /// An order whose payment time has passed; a pending one is not yet recorded as expired.
    pub fn past_deadline(self) -> Self {
        self.state(|order, _| order.expires_at(laravel::now().timestamp() - 1.minute()))
    }
}
