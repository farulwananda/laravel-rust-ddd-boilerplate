use laravel::http::Response;
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::Value;

use super::envelope::Envelope;
use super::lang;

/// A failure whose message the client may read. Any other error answers the generic text of its status, so
/// framework and internal details never leak.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct Error {
    pub message: String,
}

/// Fails with `status` and a message the client may read.
pub fn fail(status: u16, message: impl Into<String>) -> laravel::Error {
    laravel::Error::new(
        status,
        Error {
            message: message.into(),
        },
    )
}

/// The message of a 422 whose field errors are under `data`.
const MESSAGE_VALIDATION_FAILED: &str = "Ada data yang perlu diperbaiki.";

/// Renders every error in the envelope, on every path (this app is an API only, so unknown URLs answer JSON too).
/// It keeps the response's headers, such as `Retry-After`.
pub fn render_error(response: Response, error: &laravel::Error, _request: &Request) -> Response {
    let status = response.status();
    let (message, data) = if let Some(invalid) = error.downcast_ref::<InvalidInput>() {
        (
            MESSAGE_VALIDATION_FAILED.to_owned(),
            Some(lang::translate(serde_json::json!(invalid))),
        )
    } else if let Some(public) = error.downcast_ref::<Error>() {
        (public.message.clone(), None)
    } else {
        (generic_message(status).to_owned(), None)
    };

    let body: Envelope<Value> = Envelope::new(status, message, data, None);

    response.with_body(Json(body))
}

/// The text of a status for errors that carry none of their own.
fn generic_message(status: StatusCode) -> &'static str {
    match status.as_u16() {
        400 => "Permintaan tidak valid.",
        401 => "Silakan masuk terlebih dahulu.",
        403 => "Kamu tidak memiliki akses.",
        404 => "Data tidak ditemukan.",
        405 => "Permintaan ini tidak didukung.",
        413 => "Data yang dikirim terlalu besar.",
        429 => "Terlalu banyak percobaan. Coba lagi nanti.",
        503 => "Layanan sedang tidak tersedia. Coba lagi beberapa saat lagi.",
        500.. => "Terjadi kesalahan pada server.",
        _ => "Permintaan tidak dapat diproses.",
    }
}
