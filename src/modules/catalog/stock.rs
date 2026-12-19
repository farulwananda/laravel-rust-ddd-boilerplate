use std::collections::BTreeMap;

use laravel::db;
use laravel::str::Ulid;

use crate::modules::catalog::domain::Product;
use crate::shared::api;

/// Product details frozen at the moment another module used them (for example an order line).
#[derive(Clone, Debug)]
pub struct ProductSnapshot {
    pub id: u64,
    pub public_id: Ulid,
    pub name: String,
    pub price: i64,
}

/// A product can no longer be ordered: it is gone or hidden. The message is safe to show the customer.
fn product_gone() -> laravel::Error {
    api::fail(
        422,
        "Ada produk yang sudah tidak tersedia. Muat ulang halaman lalu pilih lagi.",
    )
}

fn insufficient_stock(name: &str, available: i64) -> laravel::Error {
    api::fail(422, format!("Stok {name} tinggal {available}."))
}

/// Takes the given quantities (product public id => quantity) out of stock, all or nothing (a 422 with a message
/// for the customer when a product is gone, hidden or short), and returns a snapshot
/// of each product keyed by its public id. Rows are locked in public id order, so two orders never wait on each
/// other.
pub async fn reserve_stock(quantities: &BTreeMap<Ulid, i64>) -> laravel::Result<BTreeMap<Ulid, ProductSnapshot>> {
    db::transaction(async |_| {
        let ids: Vec<Ulid> = quantities.keys().copied().collect();
        let products = Product::query()
            .filter(Product::on_sale() & Product::public_id.is_in(ids))
            .order_by(Product::public_id.asc())
            .lock_for_update()
            .get()
            .await?;

        let mut snapshots = BTreeMap::new();
        for (public_id, &quantity) in quantities {
            let Some(product) = products.iter().find(|product| product.public_id == *public_id) else {
                return Err(product_gone());
            };
            if product.stock < quantity {
                return Err(insufficient_stock(&product.name, product.stock));
            }
            Product::query()
                .filter(Product::id.eq(product.id))
                .decrement(Product::stock, quantity)
                .await?;
            snapshots.insert(
                *public_id,
                ProductSnapshot {
                    id: product.id,
                    public_id: product.public_id,
                    name: product.name.clone(),
                    price: product.price,
                },
            );
        }

        Ok(snapshots)
    })
    .await
}

/// Puts reserved quantities back in stock (an order that was not paid). Products deleted since are skipped.
pub async fn release_stock(quantities: &BTreeMap<Ulid, i64>) -> laravel::Result<()> {
    db::transaction(async |_| {
        for (public_id, &quantity) in quantities {
            Product::query()
                .filter(Product::public_id.eq(*public_id))
                .increment(Product::stock, quantity)
                .await?;
        }

        Ok(())
    })
    .await
}
