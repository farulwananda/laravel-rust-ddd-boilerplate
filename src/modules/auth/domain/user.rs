use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{Draft, Faker, Hooks, IntoCreate, create, factory, model};
use laravel::str::Ulid;
use laravel::time::Timestamp;

use super::{Role, sync_roles_and_permissions, sync_roles_of};

/// A customer, or a staff member when it holds a role.
#[model(hooks, route_key = "public_id")]
#[derive(Authenticatable)]
pub struct User {
    pub id: u64,
    pub public_id: Ulid,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: Option<PasswordHash>,
    #[serde(skip)]
    pub google_id: Option<String>,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Hooks for User {
    async fn creating(draft: &mut Draft<Self>) -> laravel::Result<()> {
        if draft.get(User::public_id).is_none() {
            draft.set(User::public_id, laravel::str::ulid());
        }

        Ok(())
    }
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Address::new(&user.email).with_name(&user.name)
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            public_id: fake.ulid(),
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    /// A Google-only account, which has no password.
    pub fn without_password(self) -> Self {
        self.state(|user, _| user.password(None::<PasswordHash>))
    }

    /// Gives each created user `role`, after making the roles and permissions tables match [`Role`].
    pub fn with_role(self, role: Role) -> Self {
        self.after_creating(move |user| async move {
            sync_roles_and_permissions().await?;
            sync_roles_of(user.id, &[role]).await
        })
    }
}
