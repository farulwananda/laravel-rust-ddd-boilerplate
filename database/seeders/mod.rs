use laravel::db::seeder;
use laravel::model::create;

use crate::modules::auth::domain::{self, Role, User};
use crate::modules::catalog::domain::{Category, Product};

/// Seeds the roles, the permissions and local/demo accounts. Every account uses the password "password".
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    auth().await?;
    catalog().await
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

#[seeder]
pub async fn catalog() -> laravel::Result<()> {
    let catalog: [(&str, &[(&str, i64)]); 3] = [
        (
            "Kopi",
            &[
                ("Kopi Gayo 250g", 85_000),
                ("Kopi Toraja 250g", 90_000),
                ("Kopi Kintamani 250g", 80_000),
            ],
        ),
        ("Teh", &[("Teh Hijau Premium", 45_000), ("Teh Melati", 25_000)]),
        (
            "Camilan",
            &[("Keripik Singkong Balado", 18_000), ("Kacang Mete Panggang", 65_000)],
        ),
    ];
    for (category, products) in catalog {
        let category = create!(Category { name: category }).await?;
        for &(name, price) in products {
            create!(Product::factory() { category: &category, name, price }).await?;
        }
    }

    Ok(())
}
