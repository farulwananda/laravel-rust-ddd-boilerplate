//! The HTTP side of the shared kernel: the response envelope, error rendering, Indonesian validation messages,
//! pagination and the shared middleware.

mod app_key;
mod envelope;
mod errors;
mod idempotency_key;
mod lang;
mod pagination;
mod security;
mod settings;

pub use app_key::require_app_key;
pub use envelope::{MESSAGE_OK, created, message, ok, respond, time};
pub use errors::{Error, fail, render_error};
pub use idempotency_key::idempotency;
pub use pagination::{Page, paginated};
pub use security::{cors_origin, security_headers, trusted_host};
pub use settings::ApiSettings;

/// Carries the app's key on every client and backoffice route ([`require_app_key`]).
pub const HEADER_API_KEY: &str = "x-api-key";
/// Makes a create safe to retry: the same key and payload return the same response.
pub const HEADER_IDEMPOTENCY_KEY: &str = "idempotency-key";
/// Set on a response replayed for a repeated `Idempotency-Key`.
pub const HEADER_IDEMPOTENT_REPLAYED: &str = "idempotent-replayed";
