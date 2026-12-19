use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("activity_log", |table| {
            table.id();
            table.string("log_name").index();
            table.string("event");
            table.string("description");
            table.string("subject_type");
            table.big_integer("subject_id").unsigned();
            table.foreign_id("causer_id").nullable().references("users").null_on_delete();
            table.json("properties");
            table.timestamp("created_at").index();
            table.index(["subject_type", "subject_id"]);
        })
        .await
}
