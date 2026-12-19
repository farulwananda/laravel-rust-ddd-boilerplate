mod app;
pub mod config;
mod console;
pub mod modules;
pub mod routes;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod testing;

pub use app::{configure, create};
pub mod shared;
