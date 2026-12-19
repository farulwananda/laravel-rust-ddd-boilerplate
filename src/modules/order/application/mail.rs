use laravel::event::{Event, listener};
use laravel::mail::{self, Mailable};
use laravel::time::Timestamp;
use serde::Serialize;

use crate::modules::auth;
use crate::modules::order::OrderPaid;
use crate::modules::order::domain::Order;

/// The receipt of a paid order. Amounts and times are formatted for Indonesian readers.
#[derive(Debug, Serialize, Mailable)]
#[mail(subject = "Pembayaran pesanan {number} berhasil", view = "mail.order-paid")]
pub struct OrderPaidMail {
    pub number: String,
    pub customer_name: String,
    pub items: Vec<OrderPaidLine>,
    pub total: String,
    pub paid_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct OrderPaidLine {
    pub name: String,
    pub quantity: i64,
    pub subtotal: String,
}

impl OrderPaidMail {
    fn new(paid: &Order, customer_name: String) -> Self {
        Self {
            number: paid.number.clone(),
            customer_name,
            items: paid
                .items
                .iter()
                .map(|item| OrderPaidLine {
                    name: item.product_name.clone(),
                    quantity: item.quantity,
                    subtotal: rupiah(item.subtotal),
                })
                .collect(),
            total: rupiah(paid.total_amount),
            paid_at: paid.paid_at.map(jakarta_time),
        }
    }
}

/// Queued, so a slow mail server never holds up the payment notification.
#[listener(queued, tries = 3)]
async fn send_order_paid_email(event: Event<OrderPaid>) -> laravel::Result<()> {
    let paid = Order::query()
        .with(Order::items_in_order())
        .find_or_fail(event.order_id)
        .await?;
    let customer = auth::find_customer(paid.user_id).await?;

    mail::to((customer.email.as_str(), customer.name.as_str()))
        .send(OrderPaidMail::new(&paid, customer.name.clone()))
        .await?;

    Ok(())
}

/// Formats an amount as `Rp85.000`.
fn rupiah(amount: i64) -> String {
    let digits = amount.unsigned_abs().to_string();
    let mut grouped = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }

    format!("{}Rp{grouped}", if amount < 0 { "-" } else { "" })
}

const MONTHS: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];

/// Formats a time as `19 Desember 2026, 14.05 WIB` (Western Indonesia Time, UTC+7 with no daylight saving).
fn jakarta_time(moment: Timestamp) -> String {
    let Ok(local) = moment.in_tz("Asia/Jakarta") else {
        return moment.to_string();
    };

    format!(
        "{} {} {}, {:02}.{:02} WIB",
        local.day(),
        MONTHS[usize::try_from(local.month() - 1).unwrap_or_default()],
        local.year(),
        local.hour(),
        local.minute()
    )
}
