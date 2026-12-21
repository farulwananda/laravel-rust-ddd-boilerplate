//! The outbox of messages between modules (`shared::messaging`). Same tables and columns in every language, so a
//! module moved to its own service reads and records messages in one format.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("outbox_messages", |table| {
            table.id();
            table.ulid("message_id").unique();
            table.string("name").index();
            table.json("payload");
            table.timestamp("occurred_at");
            table.timestamp("relayed_at").nullable().index();
        })
        .await?;

    tx.schema()
        .create("processed_messages", |table| {
            table.id();
            table.string("consumer");
            table.ulid("message_id");
            table.timestamp("processed_at").index();
            table.unique(["consumer", "message_id"]);
        })
        .await
}
