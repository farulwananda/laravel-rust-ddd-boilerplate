//! Points foreign keys into the Order (orders) and Auth (users) tables, so it runs after them.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("payments", |table| {
            table.id();
            table.ulid("public_id").unique();
            table.foreign_id("order_id").constrained().restrict_on_delete();
            table.foreign_id("user_id").constrained().restrict_on_delete();
            table.ulid("order_public_id").index();
            table.ulid("user_public_id");
            table.string("reference").unique();
            table.string("method").index();
            table.string("bank").nullable();
            table.big_integer("amount");
            table.string("status").index();
            table.string("virtual_account_customer_number").length(10).nullable().unique();
            table.string("virtual_account_number").nullable();
            table.text("qr_content").nullable();
            table.timestamp("expires_at").nullable();
            table.timestamp("paid_at").nullable();
            table.json("gateway_payload").nullable();
            table.timestamps();
        })
        .await
}
