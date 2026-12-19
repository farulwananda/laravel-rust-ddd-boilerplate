use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("access_tokens", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("name");
            table.string("ability").length(20);
            table.string("token_hash").length(64).unique();
            table.uuid("family").index();
            table.timestamp("expires_at").index();
            table.timestamps();
        })
        .await
}
