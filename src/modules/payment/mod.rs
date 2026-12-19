//! The public surface of the Payment module: its permission. It charges orders through DOKU (virtual accounts and
//! QRIS) and settles them from DOKU's notifications or a status check. The implementation lives in the submodules.

pub mod application;
pub mod backoffice;
pub mod client;
pub mod console;
pub mod doku;
pub mod domain;
pub mod webhooks;

pub const PERMISSION_VIEW: &str = "payments.view";
/// Every permission of this module; the Auth module's roles grant them.
pub const PERMISSIONS: &[&str] = &[PERMISSION_VIEW];
