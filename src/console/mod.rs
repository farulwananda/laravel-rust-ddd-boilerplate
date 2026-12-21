//! The schedule (each module's, plus the shared kernel's) and the shared kernel's commands.

use laravel::console::{Console, command};
use laravel::prelude::*;
use laravel::schedule::{self, Schedule};

use crate::modules::{auth, order, payment};
use crate::shared::{activity, messaging};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    auth::console::schedule(schedule);
    order::console::schedule(schedule);
    payment::console::schedule(schedule);
    schedule.command("activity:prune").daily();
    schedule.command("messages:relay").every_minute().without_overlapping();
    schedule.command("messages:prune").daily();
}

/// Delete activity log entries older than a year
#[command("activity:prune")]
async fn prune_activity(console: &mut Console) -> laravel::Result<()> {
    let deleted = activity::prune(365.days()).await?;
    console.info(format!("Deleted {deleted} activity log entries."));

    Ok(())
}

/// Relay module messages that were not handed to their handlers yet
#[command("messages:relay")]
async fn relay_messages(console: &mut Console) -> laravel::Result<()> {
    let relayed = messaging::relay().await?;
    console.info(format!("Relayed {relayed} message(s)."));

    Ok(())
}

/// Delete relayed module messages and processed-message records older than 30 days
#[command("messages:prune")]
async fn prune_messages(console: &mut Console) -> laravel::Result<()> {
    let deleted = messaging::prune(30.days()).await?;
    console.info(format!("Deleted {deleted} message record(s)."));

    Ok(())
}
