use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("roles", |table| {
            table.id();
            table.string("name").unique();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("permissions", |table| {
            table.id();
            table.string("name").unique();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("role_permissions", |table| {
            table.foreign_id("role_id").constrained().cascade_on_delete();
            table.foreign_id("permission_id").constrained().cascade_on_delete();
            table.primary(["role_id", "permission_id"]);
        })
        .await?;

    tx.schema()
        .create("user_roles", |table| {
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("role_id").constrained().cascade_on_delete();
            table.primary(["user_id", "role_id"]);
            table.index("role_id");
        })
        .await
}
