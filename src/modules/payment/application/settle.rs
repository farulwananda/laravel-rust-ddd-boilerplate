use laravel::db;
use laravel::event::{Event, listener};
use laravel::model::update;
use laravel::prelude::*;
use laravel::stream::TryStreamExt;

use crate::modules::order::{self, OrderExpired};
use crate::modules::payment::doku::Doku;
use crate::modules::payment::domain::{GatewayError, Payment, PaymentStatus};

/// Marks the payment with `reference` paid when the paid amount matches, from a gateway notification or a status
/// check, and marks its order paid in the same transaction. Idempotent: a paid payment is returned as it is. A
/// payment marked expired is still settled, since the gateway took the money. Returns `None` when no payment has
/// the reference or the amount does not match.
pub async fn settle(reference: &str, paid_amount: i64) -> laravel::Result<Option<Payment>> {
    db::transaction(async |_| {
        let Some(mut found) = Payment::query()
            .filter(Payment::reference.eq(reference))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(None);
        };
        if found.amount != paid_amount {
            return Ok(None);
        }
        if found.status == PaymentStatus::Paid {
            return Ok(Some(found));
        }

        found
            .update()
            .status(PaymentStatus::Paid)
            .paid_at(Some(laravel::now().timestamp()))
            .await?;
        order::mark_paid(found.order_id).await?;

        Ok(Some(found))
    })
    .await
}

/// How many payments [`check_pending`] settled and expired.
#[derive(Debug, Default)]
pub struct CheckResult {
    pub paid: u64,
    pub expired: u64,
}

/// The fallback for lost notifications: asks the gateway about each pending or expired payment at least a minute old
/// (DOKU's advice) until an hour past its expiry, so a payment made just before the deadline whose notification was
/// lost is still settled. Paid ones are settled; unpaid pending ones past expiry are marked expired. A gateway
/// failure is reported and the check moves on to the next payment.
pub async fn check_pending() -> laravel::Result<CheckResult> {
    let now = laravel::now().timestamp();
    let gateway = Doku::from_config();
    let mut pages = Payment::query()
        .filter(
            Payment::status.is_in([PaymentStatus::Pending, PaymentStatus::Expired])
                & Payment::gateway_payload.is_not_null()
                & Payment::created_at.le(now - 1.minute())
                & (Payment::expires_at.is_null() | Payment::expires_at.ge(now - 1.hour())),
        )
        .chunk_by_id(100);

    let mut result = CheckResult::default();
    while let Some(payments) = pages.try_next().await? {
        for mut candidate in payments {
            let has_been_paid = match gateway.has_been_paid(&candidate).await {
                Err(error) if error.is::<GatewayError>() => {
                    laravel::report(error);
                    continue;
                }
                other => other?,
            };

            if has_been_paid {
                settle(&candidate.reference, candidate.amount).await?;
                result.paid += 1;
            } else if candidate.status == PaymentStatus::Pending
                && candidate.expires_at.is_some_and(|expires_at| expires_at < now)
            {
                candidate.update().status(PaymentStatus::Expired).await?;
                result.expired += 1;
            }
        }
    }

    Ok(result)
}

/// Expires an order's pending payments when the order expires.
#[listener]
async fn expire_payments(event: Event<OrderExpired>) -> laravel::Result<()> {
    update!(Payment::query().filter(Payment::order_id.eq(event.order_id) & Payment::status.eq(PaymentStatus::Pending)) {
        status: PaymentStatus::Expired,
    })
    .await?;

    Ok(())
}
