//! The business modules. Each one is used by the others only through its root (`crate::modules::<module>`), never
//! through its submodules; `tests/architecture.rs` enforces it.

pub mod auth;
pub mod catalog;
pub mod order;
pub mod payment;
