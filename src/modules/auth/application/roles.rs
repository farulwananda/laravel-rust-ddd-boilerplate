use laravel::db;
use serde_json::json;

use crate::modules::auth::domain::{self, Role, User};
use crate::shared::activity::{self, Entry};

#[derive(Debug, thiserror::Error)]
pub enum RoleChangeError {
    /// Only a super admin may grant or take away the super admin role.
    #[error("only a super admin may change the super admin role")]
    SuperAdminOnly,
    /// Nobody may remove their own super admin role, so the last one cannot lock everyone out.
    #[error("a super admin may not remove their own super admin role")]
    OwnSuperAdmin,
}

/// Replaces the user's roles and records the change in the activity log.
pub async fn assign_roles(actor_id: u64, user: &User, roles: &[Role]) -> laravel::Result<Vec<Role>> {
    let actor_roles = domain::roles_of(actor_id).await?;
    let old_roles = domain::roles_of(user.id).await?;

    let grants_super_admin = roles.contains(&Role::SuperAdmin);
    let has_super_admin = old_roles.contains(&Role::SuperAdmin);
    if grants_super_admin != has_super_admin && !actor_roles.contains(&Role::SuperAdmin) {
        return Err(RoleChangeError::SuperAdminOnly.into());
    }
    if has_super_admin && !grants_super_admin && actor_id == user.id {
        return Err(RoleChangeError::OwnSuperAdmin.into());
    }

    db::transaction(async |_| {
        domain::sync_roles_of(user.id, roles).await?;
        let new_roles = domain::roles_of(user.id).await?;

        if old_roles != new_roles {
            activity::record(Entry {
                log: "auth",
                event: "updated",
                description: Some("roles.updated"),
                subject_type: "user",
                subject_id: user.id,
                properties: json!({ "old": old_roles, "attributes": new_roles }),
            })
            .await?;
        }

        Ok(new_roles)
    })
    .await
}
