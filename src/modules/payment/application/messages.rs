use laravel::model::update;

use crate::modules::order::OrderExpired;
use crate::modules::payment::domain::{Payment, PaymentStatus};
use crate::shared::messaging::Subscriptions;

pub fn subscribe(messages: &mut Subscriptions) {
    messages.on("payment.expire-payments-when-order-expired", expire_payments);
}

async fn expire_payments(expired: OrderExpired) -> laravel::Result<()> {
    update!(Payment::query().filter(Payment::order_public_id.eq(expired.order_id) & Payment::status.eq(PaymentStatus::Pending)) {
        status: PaymentStatus::Expired,
    })
    .await?;

    Ok(())
}
