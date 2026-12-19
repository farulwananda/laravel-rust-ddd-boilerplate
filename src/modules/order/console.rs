//! The Order module's console commands and their schedule.

use laravel::console::{Console, command};
use laravel::schedule::Schedule;

use crate::modules::order::application;

pub fn schedule(schedule: &mut Schedule) {
    schedule.command("orders:expire").every_minute().without_overlapping();
}

/// Expire unpaid orders whose payment time has passed and put their stock back
#[command("orders:expire")]
async fn expire_orders(console: &mut Console) -> laravel::Result<()> {
    let expired = application::expire_orders().await?;
    console.info(format!("Expired {expired} order(s)."));

    Ok(())
}
