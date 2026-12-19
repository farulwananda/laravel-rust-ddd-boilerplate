use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;

pub const MESSAGE_OK: &str = "Permintaan berhasil diproses.";

/// Every response body: `{code, success, message, data?, meta?, server_time}`. DOKU webhooks are the exception:
/// they answer in DOKU's own format.
#[derive(Serialize)]
pub(super) struct Envelope<T: Serialize> {
    pub code: u16,
    pub success: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<PageMeta>,
    pub server_time: String,
}

#[derive(Serialize)]
pub(super) struct PageMeta {
    pub current_page: u64,
    pub last_page: u64,
    pub per_page: u64,
    pub total: u64,
}

impl<T: Serialize> Envelope<T> {
    pub fn new(status: StatusCode, message: impl Into<String>, data: Option<T>, meta: Option<PageMeta>) -> Self {
        Self {
            code: status.as_u16(),
            success: !status.is_client_error() && !status.is_server_error(),
            message: message.into(),
            data,
            meta,
            server_time: laravel::now().timestamp().strftime("%Y-%m-%d %H:%M:%S").to_string(),
        }
    }

    pub fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.code).unwrap_or(StatusCode::OK);

        Json(self).with_status(status)
    }
}

pub fn respond(status: StatusCode, message: impl Into<String>, data: impl Serialize) -> Response {
    Envelope::new(status, message, Some(data), None).into_response()
}

pub fn ok(data: impl Serialize) -> Response {
    respond(StatusCode::OK, MESSAGE_OK, data)
}

pub fn created(message: impl Into<String>, data: impl Serialize) -> Response {
    respond(StatusCode::CREATED, message, data)
}

pub fn message(message: impl Into<String>) -> Response {
    Envelope::<()>::new(StatusCode::OK, message, None, None).into_response()
}

/// Formats a moment as the API shows it: ISO 8601 in UTC, as `2026-12-19T10:00:00+00:00`.
pub fn time(moment: Timestamp) -> String {
    moment.strftime("%Y-%m-%dT%H:%M:%S+00:00").to_string()
}
