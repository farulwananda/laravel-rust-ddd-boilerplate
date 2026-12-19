//! The Catalog module's client channel: the categories and products a customer may browse.

use laravel::prelude::*;
use laravel::str::Ulid;
use serde::Serialize;

use crate::modules::catalog::domain::{Category, Product};
use crate::shared::api;

pub fn routes(route: &mut Router) {
    route.get("/categories", list_categories);
    route.get("/categories/{category}", show_category);
    route.get("/products", list_products);
    route.get("/products/{product}", show_product);
}

#[derive(Serialize)]
struct CategoryResource {
    id: Ulid,
    name: String,
    slug: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    products_count: Option<u64>,
}

impl CategoryResource {
    fn new(category: &Category, products_count: Option<u64>) -> Self {
        Self {
            id: category.public_id,
            name: category.name.clone(),
            slug: category.slug.clone(),
            products_count,
        }
    }
}

#[derive(Serialize)]
struct ProductResource {
    id: Ulid,
    name: String,
    slug: String,
    description: Option<String>,
    price: i64,
    in_stock: bool,
    category: CategoryResource,
}

impl From<&Product> for ProductResource {
    fn from(product: &Product) -> Self {
        Self {
            id: product.public_id,
            name: product.name.clone(),
            slug: product.slug.clone(),
            description: product.description.clone(),
            price: product.price,
            in_stock: product.stock > 0,
            category: CategoryResource::new(&product.category, None),
        }
    }
}

/// Categories count only the products a customer can see.
async fn list_categories() -> laravel::Result<Response> {
    let categories = Category::query()
        .with_count_where(Category::products, Product::on_sale())
        .order_by(Category::name.asc())
        .get()
        .await?;
    let data: Vec<CategoryResource> = categories
        .iter()
        .map(|category| CategoryResource::new(category, Some(category.products.count())))
        .collect();

    Ok(api::ok(data))
}

async fn show_category(Params(category): Params<Ulid>) -> laravel::Result<Response> {
    let category = Category::query()
        .with_count_where(Category::products, Product::on_sale())
        .filter(Category::public_id.eq(category))
        .first()
        .await?
        .or_abort(404)?;

    Ok(api::ok(CategoryResource::new(
        &category,
        Some(category.products.count()),
    )))
}

#[laravel::query]
pub struct ProductFilters {
    category_id: Option<Ulid>,
    search: Option<String>,
}

/// Active products only.
async fn list_products(
    Query(filters): Query<ProductFilters>,
    Query(page): Query<api::Page>,
) -> laravel::Result<Response> {
    let mut products = Product::query().with(Product::category).filter(Product::on_sale());
    if let Some(category) = filters.category_id {
        products = products.filter(Product::category.exists_where(Category::public_id.eq(category)));
    }
    if let Some(search) = &filters.search {
        products = products.filter(Product::name.contains(search));
    }

    let found = products.order_by(Product::id.desc()).paginate(page.size()).await?;
    let data: Vec<ProductResource> = found.items().iter().map(ProductResource::from).collect();

    Ok(api::paginated(&found, data))
}

async fn show_product(Params(product): Params<Ulid>) -> laravel::Result<Response> {
    let product = Product::query()
        .with(Product::category)
        .filter(Product::on_sale() & Product::public_id.eq(product))
        .first()
        .await?
        .or_abort(404)?;

    Ok(api::ok(ProductResource::from(&product)))
}
