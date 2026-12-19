//! Keeps staff changes to the catalog in the activity log: who changed which fields, from what to what. The
//! listeners run at dispatch, inside the write's transaction and with the signed-in staff member as the causer.

use laravel::event::{Event, listener};
use laravel::model::{Changes, Created, Deleted, Updated};
use serde_json::{Map, Value, json};

use crate::modules::catalog::domain::{Category, Product};
use crate::shared::activity::{self, Entry};

#[listener(at_dispatch)]
async fn log_category_created(event: Event<Created<Category>>) -> laravel::Result<()> {
    record(
        "category",
        event.model.id,
        "created",
        json!({ "attributes": event.model.log_attributes() }),
    )
    .await
}

#[listener(at_dispatch)]
async fn log_category_updated(event: Event<Updated<Category>>) -> laravel::Result<()> {
    record_changes("category", event.model.id, &event.changes).await
}

#[listener(at_dispatch)]
async fn log_category_deleted(event: Event<Deleted<Category>>) -> laravel::Result<()> {
    record(
        "category",
        event.model.id,
        "deleted",
        json!({ "old": event.model.log_attributes() }),
    )
    .await
}

#[listener(at_dispatch)]
async fn log_product_created(event: Event<Created<Product>>) -> laravel::Result<()> {
    record(
        "product",
        event.model.id,
        "created",
        json!({ "attributes": event.model.log_attributes() }),
    )
    .await
}

#[listener(at_dispatch)]
async fn log_product_updated(event: Event<Updated<Product>>) -> laravel::Result<()> {
    record_changes("product", event.model.id, &event.changes).await
}

#[listener(at_dispatch)]
async fn log_product_deleted(event: Event<Deleted<Product>>) -> laravel::Result<()> {
    record(
        "product",
        event.model.id,
        "deleted",
        json!({ "old": event.model.log_attributes() }),
    )
    .await
}

/// Records only the fields that changed, and nothing when only the timestamps did.
async fn record_changes<M>(subject_type: &'static str, subject_id: u64, changes: &Changes<M>) -> laravel::Result<()> {
    let (mut old, mut new) = (Map::new(), Map::new());
    for change in changes {
        if change.column == "created_at" || change.column == "updated_at" {
            continue;
        }
        old.insert(change.column.to_owned(), activity::json_of(&change.old));
        new.insert(change.column.to_owned(), activity::json_of(&change.new));
    }
    if new.is_empty() {
        return Ok(());
    }

    record(
        subject_type,
        subject_id,
        "updated",
        json!({ "old": old, "attributes": new }),
    )
    .await
}

async fn record(
    subject_type: &'static str,
    subject_id: u64,
    event: &'static str,
    properties: Value,
) -> laravel::Result<()> {
    activity::record(Entry {
        log: "catalog",
        event,
        description: None,
        subject_type,
        subject_id,
        properties,
    })
    .await
}
