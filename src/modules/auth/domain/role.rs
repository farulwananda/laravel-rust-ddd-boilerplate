use laravel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::modules::{catalog, order, payment};

/// Required for every backoffice route.
pub const PERMISSION_ACCESS_BACKOFFICE: &str = "backoffice.access";
pub const PERMISSION_VIEW_USERS: &str = "users.view";
pub const PERMISSION_MANAGE_USERS: &str = "users.manage";

const PERMISSIONS: &[&str] = &[
    PERMISSION_ACCESS_BACKOFFICE,
    PERMISSION_VIEW_USERS,
    PERMISSION_MANAGE_USERS,
];

/// Every permission of every module, as `auth:sync-roles` stores them.
pub fn all_permissions() -> Vec<&'static str> {
    [
        PERMISSIONS,
        catalog::PERMISSIONS,
        order::PERMISSIONS,
        payment::PERMISSIONS,
    ]
    .concat()
}

/// A backoffice role. Customers have no role. Code checks permissions, never roles; the super admin differs from
/// an admin only in who may grant or take away the super admin role (`application::assign_roles`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    SuperAdmin,
    Admin,
    CatalogManager,
    Support,
}

impl Role {
    pub fn permissions(self) -> Vec<&'static str> {
        match self {
            Role::SuperAdmin | Role::Admin => all_permissions(),
            Role::CatalogManager => vec![
                PERMISSION_ACCESS_BACKOFFICE,
                catalog::PERMISSION_VIEW,
                catalog::PERMISSION_MANAGE,
            ],
            Role::Support => vec![
                PERMISSION_ACCESS_BACKOFFICE,
                PERMISSION_VIEW_USERS,
                catalog::PERMISSION_VIEW,
                order::PERMISSION_VIEW,
                payment::PERMISSION_VIEW,
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `sync_roles_and_permissions` stores only [`all_permissions`], so a role may not grant anything else.
    #[test]
    fn every_role_permission_is_listed() {
        let all = all_permissions();
        for &role in Role::VARIANTS {
            for permission in role.permissions() {
                assert!(all.contains(&permission), "{role:?} grants unlisted {permission}");
            }
        }
    }
}
