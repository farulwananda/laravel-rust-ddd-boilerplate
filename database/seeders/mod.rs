use laravel::db::seeder;
use laravel::model::create;

use crate::modules::auth::domain::{self, Role, User};

/// Seeds the roles, the permissions and local/demo accounts. Every account uses the password "password".
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    auth().await
}

#[seeder]
pub async fn auth() -> laravel::Result<()> {
    domain::sync_roles_and_permissions().await?;

    let staff = [
        ("superadmin@example.com", "Super Admin", Role::SuperAdmin),
        ("admin@example.com", "Admin", Role::Admin),
        ("catalog@example.com", "Catalog Manager", Role::CatalogManager),
        ("support@example.com", "Support", Role::Support),
    ];
    for (email, name, role) in staff {
        let user = create!(User::factory() { name, email }).await?;
        domain::sync_roles_of(user.id, &[role]).await?;
    }

    create!(User::factory() { name: "Test User", email: "test@example.com" }).await?;

    Ok(())
}
