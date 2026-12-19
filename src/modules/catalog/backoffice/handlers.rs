use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Ulid;
use laravel::validation::{Sometimes, invalid};

use super::forms::{CategoryForm, ProductForm};
use super::resources::{CategoryResource, ProductResource};
use crate::modules::catalog::domain::{self, Category, Product};
use crate::shared::api;

pub async fn list_categories() -> laravel::Result<Response> {
    let categories = Category::query()
        .with_count(Category::products)
        .order_by(Category::name.asc())
        .get()
        .await?;
    let data: Vec<CategoryResource> = categories
        .iter()
        .map(|category| CategoryResource::new(category, Some(category.products.count())))
        .collect();

    Ok(api::ok(data))
}

pub async fn show_category(Params(category): Params<Ulid>) -> laravel::Result<Response> {
    let category = Category::query()
        .with_count(Category::products)
        .filter(Category::public_id.eq(category))
        .first()
        .await?
        .or_abort(404)?;

    Ok(api::ok(CategoryResource::new(
        &category,
        Some(category.products.count()),
    )))
}

pub async fn store_category(Valid(form): Valid<CategoryForm>) -> laravel::Result<Response> {
    ensure_slug_free(&form.name, None).await?;
    let category = create!(Category { name: form.name }).await?;

    Ok(api::created(
        "Kategori berhasil dibuat.",
        CategoryResource::new(&category, None),
    ))
}

pub async fn update_category(mut category: Category, Valid(form): Valid<CategoryForm>) -> laravel::Result<Response> {
    ensure_slug_free(&form.name, Some(category.id)).await?;
    update!(category { name: form.name }).await?;

    Ok(api::respond(
        StatusCode::OK,
        "Kategori berhasil diperbarui.",
        CategoryResource::new(&category, None),
    ))
}

async fn ensure_slug_free(name: &str, ignore_id: Option<u64>) -> laravel::Result<()> {
    if domain::slug_taken(&domain::slug_for(name), ignore_id).await? {
        invalid!("name" => "Nama sudah dipakai.");
    }

    Ok(())
}

pub async fn destroy_category(category: Category) -> laravel::Result<Response> {
    if Product::query()
        .filter(Product::category_id.eq(category.id))
        .exists()
        .await?
    {
        invalid!("category" => "Kategori ini masih punya produk. Pindahkan atau hapus produknya terlebih dahulu.");
    }
    category.delete().await?;

    Ok(api::message("Kategori berhasil dihapus."))
}

#[laravel::query]
pub struct ProductFilters {
    category_id: Option<Ulid>,
    is_active: Option<bool>,
    search: Option<String>,
}

/// Every product, inactive ones included.
pub async fn list_products(
    Query(filters): Query<ProductFilters>,
    Query(page): Query<api::Page>,
) -> laravel::Result<Response> {
    let mut products = Product::query().with(Product::category);
    if let Some(category) = filters.category_id {
        products = products.filter(Product::category.exists_where(Category::public_id.eq(category)));
    }
    if let Some(is_active) = filters.is_active {
        products = products.filter(Product::is_active.eq(is_active));
    }
    if let Some(search) = &filters.search {
        products = products.filter(Product::name.contains(search));
    }

    let found = products.order_by(Product::id.desc()).paginate(page.size()).await?;
    let data: Vec<ProductResource> = found.items().iter().map(ProductResource::from).collect();

    Ok(api::paginated(&found, data))
}

pub async fn show_product(Params(product): Params<Ulid>) -> laravel::Result<Response> {
    Ok(api::ok(ProductResource::from(&find_product(product).await?)))
}

async fn find_product(public_id: Ulid) -> laravel::Result<Product> {
    Product::query()
        .with(Product::category)
        .filter(Product::public_id.eq(public_id))
        .first()
        .await?
        .or_abort(404)
}

pub async fn store_product(Valid(form): Valid<ProductForm>) -> laravel::Result<Response> {
    let category = category_of(form.category_id).await?;
    let mut product = create!(Product {
        category: &category,
        name: form.name,
        description: form.description,
        price: form.price,
        stock: form.stock,
        is_active: form.is_active.present().copied().unwrap_or(true),
    })
    .await?;
    product.load(Product::category).await?;

    Ok(api::created("Produk berhasil dibuat.", ProductResource::from(&product)))
}

pub async fn update_product(
    Params(product): Params<Ulid>,
    Valid(form): Valid<ProductForm>,
) -> laravel::Result<Response> {
    let mut product = find_product(product).await?;
    let category = category_of(form.category_id).await?;

    let mut changes = product
        .update()
        .category_id(category.id)
        .name(form.name)
        .description(form.description)
        .price(form.price)
        .stock(form.stock);
    if let Sometimes::Present(is_active) = form.is_active {
        changes = changes.is_active(is_active);
    }
    changes.await?;
    product.load(Product::category).await?;

    Ok(api::respond(
        StatusCode::OK,
        "Produk berhasil diperbarui.",
        ProductResource::from(&product),
    ))
}

pub async fn destroy_product(product: Product) -> laravel::Result<Response> {
    product.delete().await?;

    Ok(api::message("Produk berhasil dihapus."))
}

async fn category_of(public_id: Ulid) -> laravel::Result<Category> {
    Category::query()
        .filter(Category::public_id.eq(public_id))
        .first()
        .await?
        .or_abort(422)
}
