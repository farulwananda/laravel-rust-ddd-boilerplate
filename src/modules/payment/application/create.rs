use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Ulid;

use super::PaymentSettings;
use crate::modules::payment::doku::Doku;
use crate::modules::payment::domain::{
    Bank, Instruction, Payment, PaymentMethod, PaymentStatus, QrisRequest, VirtualAccountRequest,
};
use crate::modules::{auth, order};

/// Creates a VA or QRIS payment for the customer's order. An unexpired pending payment with the same method and
/// bank is returned instead of creating a second one. Fails with [`order::NotPayable`] or
/// [`crate::modules::payment::domain::GatewayError`]; a payment the gateway refused is kept as failed.
pub async fn create_payment(
    order_public_id: Ulid,
    customer_id: u64,
    method: PaymentMethod,
    bank: Option<Bank>,
) -> laravel::Result<Payment> {
    let payable = order::payable_order_for(order_public_id, customer_id).await?;
    let now = laravel::now().timestamp();

    let mut existing = Payment::query().filter(
        Payment::order_id.eq(payable.id) & Payment::method.eq(method) & Payment::status.eq(PaymentStatus::Pending),
    );
    existing = match bank {
        Some(bank) => existing.filter(Payment::bank.eq(bank)),
        None => existing.filter(Payment::bank.is_null()),
    };
    if let Some(existing) = existing.order_by(Payment::id.desc()).first().await?
        && existing.is_awaiting_payment(now)
    {
        return Ok(existing);
    }

    let customer = auth::find_customer(customer_id).await?;
    let customer_number = match method {
        PaymentMethod::VirtualAccount => Some(new_customer_number().await?),
        PaymentMethod::Qris => None,
    };
    let mut payment = create!(Payment {
        order_id: payable.id,
        order_public_id: payable.public_id,
        user_id: customer.id,
        user_public_id: customer.public_id,
        reference: format!("{}-{}", payable.number, laravel::str::random(4).to_uppercase()),
        method,
        bank,
        amount: payable.amount,
        status: PaymentStatus::Pending,
        virtual_account_customer_number: customer_number.clone(),
    })
    .await?;

    let config = laravel::config();
    let expires_at = (now + config.section::<PaymentSettings>().expiry_minutes.minutes()).min(payable.expires_at);
    let gateway = Doku::from_config();
    let instruction = match (method, bank, &customer_number) {
        (PaymentMethod::VirtualAccount, Some(bank), Some(customer_number)) => {
            gateway
                .create_virtual_account(&VirtualAccountRequest {
                    reference: &payment.reference,
                    amount: payment.amount,
                    bank,
                    customer_number,
                    customer_name: &customer.name,
                    customer_email: &customer.email,
                    expires_at,
                })
                .await
        }
        (PaymentMethod::VirtualAccount, ..) => Err(laravel::Error::msg("a virtual account payment needs a bank")),
        (PaymentMethod::Qris, ..) => {
            gateway
                .create_qris(&QrisRequest {
                    reference: &payment.reference,
                    amount: payment.amount,
                    expires_at,
                })
                .await
        }
    };
    let Instruction {
        virtual_account_number,
        qr_content,
        expires_at,
        payload,
    } = match instruction {
        Ok(instruction) => instruction,
        Err(error) => {
            payment.update().status(PaymentStatus::Failed).await?;
            return Err(error);
        }
    };

    payment
        .update()
        .virtual_account_number(virtual_account_number)
        .qr_content(qr_content)
        .expires_at(Some(expires_at))
        .gateway_payload(Some(payload))
        .await?;

    Ok(payment)
}

/// A DOKU `customerNo`: 10 digits, since a ULID won't do. Random rather than the payment id, which would let a
/// customer guess how many payments exist; the unique index stops the (1 in 10^10) collision a race could miss.
async fn new_customer_number() -> laravel::Result<String> {
    loop {
        let number = format!("{:010}", rand::random_range(0..10_000_000_000u64));
        if !Payment::query()
            .filter(Payment::virtual_account_customer_number.eq(number.as_str()))
            .exists()
            .await?
        {
            return Ok(number);
        }
    }
}
