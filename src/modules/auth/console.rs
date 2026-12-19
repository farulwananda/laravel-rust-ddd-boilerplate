//! The Auth module's console commands and their schedule.

use laravel::console::{Console, command};
use laravel::prelude::*;
use laravel::schedule::Schedule;

use crate::modules::auth::domain;

pub fn schedule(schedule: &mut Schedule) {
    schedule.command("auth:prune-tokens").daily();
}

/// Make the roles and permissions tables match the Role type (run on every deploy)
#[command("auth:sync-roles")]
async fn sync_roles(console: &mut Console) -> laravel::Result<()> {
    domain::sync_roles_and_permissions().await?;
    console.info("Roles and permissions are up to date.");

    Ok(())
}

/// Delete tokens that expired more than a day ago
#[command("auth:prune-tokens")]
async fn prune_tokens(console: &mut Console) -> laravel::Result<()> {
    let deleted = domain::prune_expired_tokens(1.day()).await?;
    console.info(format!("Deleted {deleted} expired tokens."));

    Ok(())
}
