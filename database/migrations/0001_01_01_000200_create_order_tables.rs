//! Points foreign keys into the Auth (users) and Catalog (products) tables, so it runs after them.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("orders", |table| {
            table.id();
            table.ulid("public_id").unique();
            table.foreign_id("user_id").constrained().restrict_on_delete();
            // The customer's public id, copied on create so the API can show it without reading the Auth module.
            table.ulid("user_public_id").index();
            table.string("number").unique();
            table.string("status").index();
            table.big_integer("total_amount");
            // Pay by this time, or the order expires and its stock goes back (orders:expire).
            table.timestamp("expires_at").index();
            table.timestamp("paid_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("order_items", |table| {
            table.id();
            table.foreign_id("order_id").constrained().cascade_on_delete();
            // Nullable so a product can be deleted; the line keeps its name and price snapshot.
            table.foreign_id("product_id").nullable().constrained().null_on_delete();
            table.ulid("product_public_id");
            table.string("product_name");
            table.big_integer("unit_price");
            table.big_integer("quantity");
            table.big_integer("subtotal");
            table.timestamps();
        })
        .await
}
