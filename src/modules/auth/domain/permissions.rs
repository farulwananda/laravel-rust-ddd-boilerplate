use std::collections::HashMap;
use std::hash::Hash;

use laravel::Enum as _;
use laravel::db::{self, Builder, Decode, IntoExpr, col, values};

use super::{Role, all_permissions};

#[derive(db::FromRow)]
struct UserRole {
    user_id: u64,
    name: Role,
}

/// The user's roles, sorted.
pub async fn roles_of(user_id: u64) -> laravel::Result<Vec<Role>> {
    Ok(roles_of_users(&[user_id]).await?.remove(&user_id).unwrap_or_default())
}

/// The roles of several users at once, keyed by user id.
pub async fn roles_of_users(user_ids: &[u64]) -> laravel::Result<HashMap<u64, Vec<Role>>> {
    let mut roles: HashMap<u64, Vec<Role>> = HashMap::new();
    if user_ids.is_empty() {
        return Ok(roles);
    }

    let rows: Vec<UserRole> = db::table("user_roles")
        .join("roles", col("roles.id").eq(col("user_roles.role_id")))
        .filter(col("user_roles.user_id").is_in(user_ids.to_vec()))
        .order_by(col("roles.name").asc())
        .select(["user_roles.user_id", "roles.name"])
        .get()
        .await?;
    for row in rows {
        roles.entry(row.user_id).or_default().push(row.name);
    }

    Ok(roles)
}

/// Every permission the user's roles grant, sorted.
pub async fn permissions_of(user_id: u64) -> laravel::Result<Vec<String>> {
    granted(user_id)
        .distinct()
        .order_by(col("permissions.name").asc())
        .pluck("permissions.name")
        .await
}

pub async fn has_permission(user_id: u64, permission: &str) -> laravel::Result<bool> {
    granted(user_id)
        .filter(col("permissions.name").eq(permission))
        .exists()
        .await
}

fn granted(user_id: u64) -> Builder {
    db::table("user_roles")
        .join(
            "role_permissions",
            col("role_permissions.role_id").eq(col("user_roles.role_id")),
        )
        .join(
            "permissions",
            col("permissions.id").eq(col("role_permissions.permission_id")),
        )
        .filter(col("user_roles.user_id").eq(user_id))
}

pub async fn users_with_role(role: Role) -> laravel::Result<Vec<u64>> {
    db::table("user_roles")
        .join("roles", col("roles.id").eq(col("user_roles.role_id")))
        .filter(col("roles.name").eq(role))
        .pluck("user_roles.user_id")
        .await
}

/// Replaces the user's roles. The roles must already exist ([`sync_roles_and_permissions`]).
pub async fn sync_roles_of(user_id: u64, roles: &[Role]) -> laravel::Result<()> {
    db::transaction(async |_| {
        db::table("user_roles")
            .filter(col("user_id").eq(user_id))
            .delete()
            .await?;
        if roles.is_empty() {
            return Ok(());
        }

        let ids: Vec<u64> = db::table("roles")
            .filter(col("name").is_in(roles.to_vec()))
            .pluck("id")
            .await?;
        db::table("user_roles")
            .insert(
                ids.into_iter()
                    .map(|role_id| values! { user_id: user_id, role_id: role_id })
                    .collect::<Vec<_>>(),
            )
            .await?;

        Ok(())
    })
    .await
}

/// Makes the roles and permissions tables match [`Role`]. Idempotent: run it on every deploy (`auth:sync-roles`,
/// also run by the seeder) after adding a permission or changing a role.
pub async fn sync_roles_and_permissions() -> laravel::Result<()> {
    db::transaction(async |_| {
        let permissions: Vec<String> = all_permissions().into_iter().map(str::to_owned).collect();
        let permission_ids = ensure_named("permissions", &permissions).await?;
        let role_ids = ensure_named("roles", Role::VARIANTS).await?;

        for role in Role::VARIANTS {
            let role_id = role_ids[role];
            db::table("role_permissions")
                .filter(col("role_id").eq(role_id))
                .delete()
                .await?;

            let rows: Vec<_> = role
                .permissions()
                .into_iter()
                .map(|permission| values! { role_id: role_id, permission_id: permission_ids[permission] })
                .collect();
            db::table("role_permissions").insert(rows).await?;
        }

        Ok(())
    })
    .await
}

/// Inserts the missing `names` into `table` and returns the id of each.
async fn ensure_named<N>(table: &str, names: &[N]) -> laravel::Result<HashMap<N, u64>>
where
    N: IntoExpr + Decode + Clone + Eq + Hash + Send + Sync + 'static,
{
    let now = laravel::now().timestamp();
    let rows: Vec<_> = names
        .iter()
        .map(|name| values! { name: name.clone(), created_at: now, updated_at: now })
        .collect();
    db::table(table).insert_or_ignore(rows).await?;

    let found: Vec<(u64, N)> = db::table(table)
        .filter(col("name").is_in(names.to_vec()))
        .select(["id", "name"])
        .get()
        .await?;
    if found.len() != names.len() {
        return Err(laravel::Error::msg(format!(
            "{table}: found {} of {} names after insert",
            found.len(),
            names.len()
        )));
    }

    Ok(found.into_iter().map(|(id, name)| (name, id)).collect())
}
