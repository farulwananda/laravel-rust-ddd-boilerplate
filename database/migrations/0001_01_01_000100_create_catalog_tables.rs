use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("categories", |table| {
            table.id();
            table.ulid("public_id").unique();
            table.string("name").unique();
            table.string("slug").unique();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("products", |table| {
            table.id();
            table.ulid("public_id").unique();
            table.foreign_id("category_id").constrained().restrict_on_delete();
            table.string("name");
            table.string("slug").unique();
            table.text("description").nullable();
            table.big_integer("price");
            table.big_integer("stock").default(0);
            table.boolean("is_active").default(true).index();
            table.timestamps();
        })
        .await
}
