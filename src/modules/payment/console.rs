//! The Payment module's console commands and their schedule.

use laravel::console::{Console, command};
use laravel::schedule::Schedule;

use crate::modules::payment::application;

pub fn schedule(schedule: &mut Schedule) {
    schedule
        .command("payments:check-pending")
        .every_five_minutes()
        .without_overlapping();
}

/// Ask the payment gateway about pending payments whose notification may have been lost
#[command("payments:check-pending")]
async fn check_pending(console: &mut Console) -> laravel::Result<()> {
    let result = application::check_pending().await?;
    console.info(format!(
        "Settled {} payment(s), expired {}.",
        result.paid, result.expired
    ));

    Ok(())
}
