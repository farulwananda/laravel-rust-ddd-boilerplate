use laravel::model::{Changes, Draft, Faker, HasMany, Hooks, IntoCreate, create, factory, model};
use laravel::str::{Str, Ulid};
use laravel::time::Timestamp;
use serde_json::{Value, json};

use super::{Product, title_case};

#[model(hooks, route_key = "public_id")]
pub struct Category {
    pub id: u64,
    pub public_id: Ulid,
    pub name: String,
    pub slug: String,
    #[has_many]
    pub products: HasMany<Product>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A category's slug. A name with no letters or digits ("!!!") gets a random slug, so it neither ends up empty nor
/// clashes.
pub fn slug_for(name: &str) -> String {
    let slug = name.slug();
    if slug.is_empty() {
        laravel::str::random(8).to_lowercase()
    } else {
        slug
    }
}

/// Whether another category already has `slug`. Names that differ only in punctuation or case ("Kopi & Susu",
/// "kopi susu") make the same slug.
pub async fn slug_taken(slug: &str, ignore_id: Option<u64>) -> laravel::Result<bool> {
    let mut query = Category::query().filter(Category::slug.eq(slug));
    if let Some(id) = ignore_id {
        query = query.filter(Category::id.ne(id));
    }

    query.exists().await
}

impl Category {
    /// The fields the activity log keeps.
    pub fn log_attributes(&self) -> Value {
        json!({ "public_id": self.public_id, "name": self.name, "slug": self.slug })
    }
}

impl Hooks for Category {
    async fn creating(draft: &mut Draft<Self>) -> laravel::Result<()> {
        if draft.get(Category::public_id).is_none() {
            draft.set(Category::public_id, laravel::str::ulid());
        }
        if let Some(slug) = draft.get(Category::name).map(|name| slug_for(name)) {
            draft.set(Category::slug, slug);
        }

        Ok(())
    }

    /// Keeps the slug in step with the name.
    async fn updating(&mut self, changes: &Changes<Self>) -> laravel::Result<()> {
        if changes.has(Category::name) {
            self.slug = slug_for(&self.name);
        }

        Ok(())
    }
}

#[factory(Category)]
pub struct CategoryFactory;

impl CategoryFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Category> {
        create!(Category {
            public_id: fake.ulid(),
            name: title_case(&format!("{} {}", fake.unique().word(), fake.word())),
        })
    }
}
