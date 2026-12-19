use laravel::model::{Draft, Faker, Hooks, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Ulid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::shared::public_id;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PaymentMethod {
    VirtualAccount,
    Qris,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum Bank {
    Bca,
    Bri,
    Mandiri,
    Bni,
}

/// How a customer pays: a virtual account at one bank, or QRIS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    VirtualAccount(Bank),
    Qris,
}

impl Channel {
    pub fn method(self) -> PaymentMethod {
        match self {
            Channel::VirtualAccount(_) => PaymentMethod::VirtualAccount,
            Channel::Qris => PaymentMethod::Qris,
        }
    }

    pub fn bank(self) -> Option<Bank> {
        match self {
            Channel::VirtualAccount(bank) => Some(bank),
            Channel::Qris => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum PaymentStatus {
    Pending,
    Paid,
    Failed,
    Expired,
}

#[model(hooks, route_key = "public_id")]
pub struct Payment {
    pub id: u64,
    pub public_id: Ulid,
    pub order_id: u64,
    pub user_id: u64,
    /// Public ids of the order and customer, copied on create so the API can show them without reading other
    /// modules.
    pub order_public_id: Ulid,
    pub user_public_id: Ulid,
    pub reference: String,
    pub method: PaymentMethod,
    pub bank: Option<Bank>,
    pub amount: i64,
    pub status: PaymentStatus,
    /// DOKU `customerNo` of a VA payment: random digits, so the VA number does not reveal how many payments exist.
    pub virtual_account_customer_number: Option<String>,
    pub virtual_account_number: Option<String>,
    pub qr_content: Option<String>,
    pub expires_at: Option<Timestamp>,
    pub paid_at: Option<Timestamp>,
    /// The raw gateway response, kept for support and audits.
    #[serde(skip)]
    pub gateway_payload: Option<Value>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Payment {
    /// Whether the customer may still pay this payment.
    pub fn is_awaiting_payment(&self, now: Timestamp) -> bool {
        self.status == PaymentStatus::Pending && self.expires_at.is_none_or(|expires_at| expires_at > now)
    }
}

impl Hooks for Payment {
    async fn creating(draft: &mut Draft<Self>) -> laravel::Result<()> {
        public_id::assign(draft, Payment::public_id);

        Ok(())
    }
}

/// Payments need an order: `Payment::factory().for_order(..)`.
#[factory(Payment)]
pub struct PaymentFactory;

impl PaymentFactory {
    /// A pending BCA virtual account payment, due in an hour.
    fn definition(fake: &mut Faker) -> impl IntoCreate<Payment> {
        let customer_number = format!("{:010}", fake.unique().number(0..=9_999_999_999i64));

        create!(Payment {
            reference: format!("PAY{}", fake.unique().alphanumeric(12)),
            method: PaymentMethod::VirtualAccount,
            bank: Some(Bank::Bca),
            amount: 150_000i64,
            status: PaymentStatus::Pending,
            virtual_account_number: Some(format!("19008{customer_number}")),
            virtual_account_customer_number: Some(customer_number),
            expires_at: Some(laravel::now().timestamp() + 1.hour()),
        })
    }

    /// Payments of an order (and its customer), for the order's total.
    pub fn for_order(
        self,
        order_id: u64,
        order_public_id: Ulid,
        user_id: u64,
        user_public_id: Ulid,
        amount: i64,
    ) -> Self {
        self.state(move |payment, _| {
            payment
                .order_id(order_id)
                .order_public_id(order_public_id)
                .user_id(user_id)
                .user_public_id(user_public_id)
                .amount(amount)
        })
    }

    /// A QRIS payment DOKU has accepted, created five minutes ago.
    pub fn qris(self) -> Self {
        self.state(|payment, _| {
            payment
                .method(PaymentMethod::Qris)
                .bank(None::<Bank>)
                .virtual_account_customer_number(None::<String>)
                .virtual_account_number(None::<String>)
                .gateway_payload(Some(json!({ "referenceNo": laravel::str::random(12) })))
                .created_at(laravel::now().timestamp() - 5.minutes())
        })
    }
}
