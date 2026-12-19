use laravel::str::Ulid;
use serde::Serialize;

use crate::modules::auth::domain::{Role, User};
use crate::shared::api;

#[derive(Serialize)]
pub struct UserResource {
    id: Ulid,
    name: String,
    email: String,
    email_verified_at: Option<String>,
    roles: Vec<Role>,
    has_password: bool,
    google_linked: bool,
    created_at: String,
    updated_at: String,
}

impl UserResource {
    pub fn new(user: &User, roles: Vec<Role>) -> Self {
        Self {
            id: user.public_id,
            name: user.name.clone(),
            email: user.email.clone(),
            email_verified_at: user.email_verified_at.map(api::time),
            roles,
            has_password: user.password.is_some(),
            google_linked: user.google_id.is_some(),
            created_at: api::time(user.created_at),
            updated_at: api::time(user.updated_at),
        }
    }
}

/// The signed-in staff member with their effective permissions, so the admin panel can show or hide menus.
#[derive(Serialize)]
pub struct StaffResource {
    #[serde(flatten)]
    pub user: UserResource,
    pub permissions: Vec<String>,
}

#[derive(Serialize)]
pub struct RoleResource {
    pub name: Role,
    pub permissions: Vec<&'static str>,
}
