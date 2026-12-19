use laravel::config::Section;
use laravel::http::{Next, middleware};
use laravel::prelude::*;
use subtle::ConstantTimeEq;

use super::{ApiSettings, HEADER_API_KEY, fail};

/// Lets only the app's own clients (frontend, mobile, backoffice) call client and backoffice routes: they send the
/// API key in `X-Api-Key`. It fails closed: with no key configured every request is refused.
#[middleware]
pub async fn require_app_key(
    settings: Section<ApiSettings>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let sent = request.header(HEADER_API_KEY).unwrap_or_default().trim();
    let valid = settings.api_key.trim();

    if valid.is_empty() || sent.is_empty() || !bool::from(sent.as_bytes().ct_eq(valid.as_bytes())) {
        return Err(fail(
            401,
            "Aplikasi ini tidak dikenali. Muat ulang halaman lalu coba lagi.",
        ));
    }

    Ok(next.run(request).await)
}
