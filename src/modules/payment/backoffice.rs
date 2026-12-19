//! The Payment module's backoffice channel: staff read every payment.

use laravel::prelude::*;
use laravel::str::Ulid;
use serde::Serialize;
use serde_json::Value;

use crate::modules::auth::require_permission;
use crate::modules::payment::PERMISSION_VIEW;
use crate::modules::payment::domain::{Bank, Payment, PaymentMethod, PaymentStatus};
use crate::shared::api;

pub fn routes(route: &mut Router) {
    route.middleware(require_permission(PERMISSION_VIEW)).group(|route| {
        route.get("/payments", list_payments);
        route.get("/payments/{payment}", show_payment);
    });
}

#[derive(Serialize)]
struct PaymentResource {
    id: Ulid,
    order_id: Ulid,
    user_id: Ulid,
    reference: String,
    method: PaymentMethod,
    bank: Option<Bank>,
    amount: i64,
    status: PaymentStatus,
    virtual_account_number: Option<String>,
    expires_at: Option<String>,
    paid_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    gateway_payload: Option<Value>,
    created_at: String,
}

impl From<&Payment> for PaymentResource {
    fn from(payment: &Payment) -> Self {
        Self {
            id: payment.public_id,
            order_id: payment.order_public_id,
            user_id: payment.user_public_id,
            reference: payment.reference.clone(),
            method: payment.method,
            bank: payment.bank,
            amount: payment.amount,
            status: payment.status,
            virtual_account_number: payment.virtual_account_number.clone(),
            expires_at: payment.expires_at.map(api::time),
            paid_at: payment.paid_at.map(api::time),
            gateway_payload: None,
            created_at: api::time(payment.created_at),
        }
    }
}

#[laravel::query]
pub struct PaymentFilters {
    status: Option<PaymentStatus>,
    method: Option<PaymentMethod>,
    order_id: Option<Ulid>,
    /// Matches the reference.
    search: Option<String>,
}

async fn list_payments(
    Query(filters): Query<PaymentFilters>,
    Query(page): Query<api::Page>,
) -> laravel::Result<Response> {
    let mut payments = Payment::query();
    if let Some(status) = filters.status {
        payments = payments.filter(Payment::status.eq(status));
    }
    if let Some(method) = filters.method {
        payments = payments.filter(Payment::method.eq(method));
    }
    if let Some(order_id) = filters.order_id {
        payments = payments.filter(Payment::order_public_id.eq(order_id));
    }
    if let Some(search) = &filters.search {
        payments = payments.filter(Payment::reference.contains(search));
    }

    let found = payments.order_by(Payment::id.desc()).paginate(page.size()).await?;
    let data: Vec<PaymentResource> = found.items().iter().map(PaymentResource::from).collect();

    Ok(api::paginated(&found, data))
}

/// Includes the raw gateway response, for support.
async fn show_payment(payment: Payment) -> Response {
    let mut resource = PaymentResource::from(&payment);
    resource.gateway_payload = payment.gateway_payload;

    api::ok(resource)
}
