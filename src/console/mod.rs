//! The schedule (each module's, plus the shared kernel's) and the shared kernel's commands.

use laravel::console::{Console, command};
use laravel::prelude::*;
use laravel::schedule::{self, Schedule};

use crate::modules::{auth, order, payment};
use crate::shared::activity;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    auth::console::schedule(schedule);
    order::console::schedule(schedule);
    payment::console::schedule(schedule);
    schedule.command("activity:prune").daily();
}

/// Delete activity log entries older than a year
#[command("activity:prune")]
async fn prune_activity(console: &mut Console) -> laravel::Result<()> {
    let deleted = activity::prune(365.days()).await?;
    console.info(format!("Deleted {deleted} activity log entries."));

    Ok(())
}
