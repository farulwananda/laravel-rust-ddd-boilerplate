use laravel::prelude::*;

use super::resources::{RoleResource, StaffResource, UserResource};
use crate::modules::auth::application::{self, RoleChangeError};
use crate::modules::auth::domain::{self, Role, User};
use crate::modules::auth::user_id;
use crate::shared::api;

pub async fn me(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let roles = domain::roles_of(user.id).await?;
    let permissions = domain::permissions_of(user.id).await?;

    Ok(api::ok(StaffResource {
        user: UserResource::new(&user, roles),
        permissions,
    }))
}

/// The roles and the permissions each one grants. Roles are defined in code ([`Role`]).
pub async fn list_roles() -> Response {
    let roles: Vec<RoleResource> = Role::ALL
        .into_iter()
        .map(|role| RoleResource {
            name: role,
            permissions: role.permissions(),
        })
        .collect();

    api::ok(roles)
}

#[laravel::query]
pub struct UserFilters {
    /// Matches the name or email.
    search: Option<String>,
    /// A role name; an unknown one is ignored.
    role: Option<Role>,
}

pub async fn list_users(
    Query(filters): Query<UserFilters>,
    Query(page): Query<api::Page>,
) -> laravel::Result<Response> {
    let mut users = User::query();
    if let Some(search) = &filters.search {
        users = users.filter(User::name.contains(search) | User::email.contains(search));
    }
    if let Some(role) = filters.role {
        users = users.filter(User::id.is_in(domain::users_with_role(role).await?));
    }

    let found = users.order_by(User::id.desc()).paginate(page.size()).await?;
    let ids: Vec<u64> = found.items().iter().map(|user| user.id).collect();
    let mut roles = domain::roles_of_users(&ids).await?;
    let data: Vec<UserResource> = found
        .items()
        .iter()
        .map(|user| UserResource::new(user, roles.remove(&user.id).unwrap_or_default()))
        .collect();

    Ok(api::paginated(&found, data))
}

pub async fn show_user(user: User) -> laravel::Result<Response> {
    let roles = domain::roles_of(user.id).await?;

    Ok(api::ok(UserResource::new(&user, roles)))
}

#[laravel::input]
#[validate(anyone)]
pub struct AssignRolesForm {
    #[validate(present, distinct, each(required).label("peran"), label = "peran")]
    roles: Vec<Role>,
}

pub async fn update_user_roles(user: User, Valid(form): Valid<AssignRolesForm>) -> laravel::Result<Response> {
    let roles = match application::assign_roles(user_id(), &user, &form.roles).await {
        Err(error) => match error.downcast_ref::<RoleChangeError>() {
            Some(RoleChangeError::SuperAdminOnly) => {
                return Err(api::fail(
                    403,
                    "Hanya super admin yang bisa mengubah peran super admin.",
                ));
            }
            Some(RoleChangeError::OwnSuperAdmin) => {
                return Err(api::fail(
                    403,
                    "Kamu tidak bisa melepas peran super admin dari akunmu sendiri.",
                ));
            }
            None => return Err(error),
        },
        Ok(roles) => roles,
    };

    Ok(api::respond(
        StatusCode::OK,
        "Peran pengguna berhasil diperbarui.",
        UserResource::new(&user, roles),
    ))
}
