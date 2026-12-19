//! The Payment module's client channel: a customer pays an order and follows the payment.

use laravel::auth::Authenticate;
use laravel::prelude::*;
use laravel::str::Ulid;
use laravel::validation::invalid;
use serde::Serialize;

use crate::modules::auth::AccessTokens;
use crate::modules::order::NotPayable;
use crate::modules::payment::application;
use crate::modules::payment::domain::{Bank, Channel, GatewayError, Payment, PaymentMethod, PaymentStatus};
use crate::shared::{actor, api};

pub fn routes(route: &mut Router) {
    route.middleware(Authenticate::via::<AccessTokens>()).group(|route| {
        route
            .post("/orders/{order}/payments", create_payment)
            .middleware(api::idempotency);
        route.get("/payments/{payment}", show_payment);
    });
}

#[derive(Serialize)]
struct PaymentResource {
    id: Ulid,
    order_id: Ulid,
    reference: String,
    method: PaymentMethod,
    bank: Option<Bank>,
    amount: i64,
    status: PaymentStatus,
    virtual_account_number: Option<String>,
    qr_content: Option<String>,
    expires_at: Option<String>,
    paid_at: Option<String>,
}

impl From<&Payment> for PaymentResource {
    fn from(payment: &Payment) -> Self {
        Self {
            id: payment.public_id,
            order_id: payment.order_public_id,
            reference: payment.reference.clone(),
            method: payment.method,
            bank: payment.bank,
            amount: payment.amount,
            status: payment.status,
            virtual_account_number: payment.virtual_account_number.clone(),
            qr_content: payment.qr_content.clone(),
            expires_at: payment.expires_at.map(api::time),
            paid_at: payment.paid_at.map(api::time),
        }
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreatePaymentForm {
    #[validate(required, label = "metode pembayaran")]
    method: PaymentMethod,
    #[validate(label = "bank")]
    bank: Option<Bank>,
}

async fn create_payment(
    Params(order): Params<Ulid>,
    Valid(form): Valid<CreatePaymentForm>,
) -> laravel::Result<Response> {
    let channel = match (form.method, form.bank) {
        (PaymentMethod::VirtualAccount, Some(bank)) => Channel::VirtualAccount(bank),
        (PaymentMethod::VirtualAccount, None) => invalid!("bank" => "Bank wajib diisi."),
        (PaymentMethod::Qris, None) => Channel::Qris,
        (PaymentMethod::Qris, Some(_)) => invalid!("bank" => "Bank tidak boleh diisi."),
    };
    let customer_id = actor::user_id().or_abort(401)?;
    let payment = match application::create_payment(order, customer_id, channel).await {
        Ok(payment) => payment,
        Err(error) => {
            if let Some(not_payable) = error.downcast_ref::<NotPayable>() {
                invalid!("order" => not_payable.message.clone());
            }
            if error.is::<GatewayError>() {
                laravel::report(error);
                return Err(api::fail(
                    502,
                    "Layanan pembayaran sedang gangguan. Coba lagi beberapa saat lagi.",
                ));
            }
            return Err(error);
        }
    };

    Ok(api::created(
        "Pembayaran berhasil dibuat.",
        PaymentResource::from(&payment),
    ))
}

async fn show_payment(payment: Payment) -> laravel::Result<Response> {
    if Some(payment.user_id) != actor::user_id() {
        laravel::abort!(403);
    }

    Ok(api::ok(PaymentResource::from(&payment)))
}
