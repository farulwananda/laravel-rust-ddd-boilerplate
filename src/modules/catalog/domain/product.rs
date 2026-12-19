use laravel::db::Condition;
use laravel::model::{BelongsTo, Draft, Faker, Hooks, IntoCreate, create, factory, model};
use laravel::str::{Str, Ulid};
use laravel::time::Timestamp;
use serde_json::{Value, json};

use super::{Category, title_case};

#[model(hooks, route_key = "public_id")]
pub struct Product {
    pub id: u64,
    pub public_id: Ulid,
    pub category_id: u64,
    #[belongs_to]
    pub category: BelongsTo<Category>,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub price: i64,
    pub stock: i64,
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Product {
    /// The products on sale.
    pub fn on_sale() -> Condition {
        Product::is_active.eq(true)
    }

    /// The fields the activity log keeps.
    pub fn log_attributes(&self) -> Value {
        json!({
            "public_id": self.public_id,
            "category_id": self.category_id,
            "name": self.name,
            "slug": self.slug,
            "description": self.description,
            "price": self.price,
            "stock": self.stock,
            "is_active": self.is_active,
        })
    }
}

impl Hooks for Product {
    /// Makes the slug from the first name and keeps it on rename, so product links stay valid; the suffix keeps
    /// products with the same name apart.
    async fn creating(draft: &mut Draft<Self>) -> laravel::Result<()> {
        if draft.get(Product::public_id).is_none() {
            draft.set(Product::public_id, laravel::str::ulid());
        }
        if draft.get(Product::slug).is_none() {
            let name = draft.get(Product::name).map(|name| name.slug()).unwrap_or_default();
            let slug = format!("{name}-{}", laravel::str::random(6).to_lowercase());
            draft.set(Product::slug, slug.trim_start_matches('-').to_owned());
        }

        Ok(())
    }
}

#[factory(Product)]
pub struct ProductFactory;

impl ProductFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Product> {
        create!(Product {
            public_id: fake.ulid(),
            category: Category::factory(),
            name: title_case(&format!("{} {}", fake.unique().word(), fake.words(2))),
            description: Some(fake.sentence()),
            price: fake.number(10..=500i64) * 1000,
            stock: fake.number(5..=50i64),
            is_active: true,
        })
    }

    /// A product hidden from customers.
    pub fn inactive(self) -> Self {
        self.state(|product, _| product.is_active(false))
    }
}
