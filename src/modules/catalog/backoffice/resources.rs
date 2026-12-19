use laravel::str::Ulid;
use serde::Serialize;

use crate::modules::catalog::domain::{Category, Product};
use crate::shared::api;

#[derive(Serialize)]
pub struct CategoryResource {
    id: Ulid,
    name: String,
    slug: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    products_count: Option<u64>,
    created_at: String,
    updated_at: String,
}

impl CategoryResource {
    pub fn new(category: &Category, products_count: Option<u64>) -> Self {
        Self {
            id: category.public_id,
            name: category.name.clone(),
            slug: category.slug.clone(),
            products_count,
            created_at: api::time(category.created_at),
            updated_at: api::time(category.updated_at),
        }
    }
}

#[derive(Serialize)]
pub struct ProductResource {
    id: Ulid,
    name: String,
    slug: String,
    description: Option<String>,
    price: i64,
    stock: i64,
    is_active: bool,
    category: CategoryResource,
    created_at: String,
    updated_at: String,
}

impl From<&Product> for ProductResource {
    fn from(product: &Product) -> Self {
        Self {
            id: product.public_id,
            name: product.name.clone(),
            slug: product.slug.clone(),
            description: product.description.clone(),
            price: product.price,
            stock: product.stock,
            is_active: product.is_active,
            category: CategoryResource::new(&product.category, None),
            created_at: api::time(product.created_at),
            updated_at: api::time(product.updated_at),
        }
    }
}
