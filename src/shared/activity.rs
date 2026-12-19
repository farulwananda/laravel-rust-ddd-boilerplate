//! Records who changed what (the activity log): catalog changes and role changes. The causer is the signed-in
//! user of the request, if any.

use laravel::db::{self, col, values};
use laravel::prelude::*;
use laravel::time::Span;
use serde_json::{Value, json};

/// The context key the access-token guard stores the signed-in user's id under.
pub const CAUSER_CONTEXT_KEY: &str = "user_id";

/// One change to record.
pub struct Entry<'a> {
    /// Groups entries, such as "catalog" or "auth".
    pub log: &'a str,
    /// What happened to the subject: "created", "updated" or "deleted".
    pub event: &'a str,
    /// Names the change, such as "roles.updated"; `None` uses the event.
    pub description: Option<&'a str>,
    /// The changed record, such as "product" and its id.
    pub subject_type: &'a str,
    pub subject_id: u64,
    /// The change itself, usually `{"old": ..., "attributes": ...}`.
    pub properties: Value,
}

/// Writes `entry` to the activity log.
pub async fn record(entry: Entry<'_>) -> laravel::Result<()> {
    let causer = laravel::context::get::<u64>(CAUSER_CONTEXT_KEY);

    db::table("activity_log")
        .insert(values! {
            log_name: entry.log,
            event: entry.event,
            description: entry.description.unwrap_or(entry.event),
            subject_type: entry.subject_type,
            subject_id: entry.subject_id,
            causer_id: causer,
            properties: db::Json(entry.properties),
            created_at: laravel::now().timestamp(),
        })
        .await
        .with_context(|| {
            format!(
                "recording {} activity on {} {}",
                entry.event, entry.subject_type, entry.subject_id
            )
        })?;

    Ok(())
}

/// Deletes entries older than `keep`.
pub async fn prune(keep: Span) -> laravel::Result<u64> {
    let cutoff = (laravel::now() - keep).timestamp();

    db::table("activity_log")
        .filter(col("created_at").lt(cutoff))
        .delete()
        .await
}

/// A database value as JSON, for the old and new values of an update.
pub fn json_of(value: &db::Value<'_>) -> Value {
    match value {
        db::Value::Boolean(value) => json!(value),
        db::Value::SmallInteger(value) => json!(value),
        db::Value::Integer(value) => json!(value),
        db::Value::BigInteger(value) => json!(value),
        db::Value::UnsignedInteger(value) => json!(value),
        db::Value::Real(value) => json!(value),
        db::Value::Double(value) => json!(value),
        db::Value::Text(value) => json!(value),
        db::Value::Timestamp(value) => json!(value.map(|time| time.to_string())),
        db::Value::Ulid(value) => json!(value),
        db::Value::Uuid(value) => json!(value),
        _ => Value::Null,
    }
}
