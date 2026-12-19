//! The public surface of the Catalog module: its permissions and the stock API the Order module uses. The rest of
//! its implementation lives in the submodules.

pub mod application;
pub mod backoffice;
pub mod client;
pub mod domain;
mod stock;

pub use stock::{ProductSnapshot, ProductUnavailable, release_stock, reserve_stock};

pub const PERMISSION_VIEW: &str = "catalog.view";
pub const PERMISSION_MANAGE: &str = "catalog.manage";
/// Every permission of this module; the Auth module's roles grant them.
pub const PERMISSIONS: &[&str] = &[PERMISSION_VIEW, PERMISSION_MANAGE];
