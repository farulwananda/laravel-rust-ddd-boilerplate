use laravel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::modules::{catalog, order, payment};

/// Required for every backoffice route.
pub const PERMISSION_ACCESS_BACKOFFICE: &str = "backoffice.access";
pub const PERMISSION_VIEW_USERS: &str = "users.view";
pub const PERMISSION_MANAGE_USERS: &str = "users.manage";

/// A backoffice role. Customers have no role. Code checks permissions, never roles; the super admin differs from
/// an admin only in who may grant or take away the super admin role (`application::assign_roles`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    SuperAdmin,
    Admin,
    CatalogManager,
    Support,
}

impl Role {
    /// Every role.
    pub const ALL: [Role; 4] = [Role::SuperAdmin, Role::Admin, Role::CatalogManager, Role::Support];

    /// The role's name as stored and shown, such as `super-admin`.
    pub fn name(self) -> &'static str {
        match self {
            Role::SuperAdmin => "super-admin",
            Role::Admin => "admin",
            Role::CatalogManager => "catalog-manager",
            Role::Support => "support",
        }
    }

    /// What the role may do.
    pub fn permissions(self) -> Vec<&'static str> {
        match self {
            Role::SuperAdmin | Role::Admin => ALL_PERMISSIONS.to_vec(),
            Role::CatalogManager => {
                vec![
                    PERMISSION_ACCESS_BACKOFFICE,
                    catalog::PERMISSION_VIEW,
                    catalog::PERMISSION_MANAGE,
                ]
            }
            Role::Support => vec![
                PERMISSION_ACCESS_BACKOFFICE,
                PERMISSION_VIEW_USERS,
                catalog::PERMISSION_VIEW,
            ],
        }
    }
}

/// Every permission of every module.
pub const ALL_PERMISSIONS: &[&str] = &[
    PERMISSION_ACCESS_BACKOFFICE,
    PERMISSION_VIEW_USERS,
    PERMISSION_MANAGE_USERS,
    catalog::PERMISSION_VIEW,
    catalog::PERMISSION_MANAGE,
    order::PERMISSION_VIEW,
    payment::PERMISSION_VIEW,
];

#[cfg(test)]
mod tests {
    use super::*;

    /// `sync_roles_and_permissions` stores only [`ALL_PERMISSIONS`], so a role may not grant anything else.
    #[test]
    fn every_role_permission_is_listed() {
        for role in Role::ALL {
            for permission in role.permissions() {
                assert!(
                    ALL_PERMISSIONS.contains(&permission),
                    "{} grants unlisted {permission}",
                    role.name()
                );
            }
        }
    }
}
