use super::{mark_paid, send_order_paid_email};
use crate::modules::payment::PaymentSucceeded;
use crate::shared::messaging::Subscriptions;

pub fn subscribe(messages: &mut Subscriptions) {
    messages
        .on(
            "order.mark-paid-when-payment-succeeded",
            mark_paid_when_payment_succeeded,
        )
        .on("order.send-order-paid-email", send_order_paid_email);
}

async fn mark_paid_when_payment_succeeded(succeeded: PaymentSucceeded) -> laravel::Result<()> {
    mark_paid(succeeded.order_id).await
}
