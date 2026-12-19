use laravel::axum::body::{Body, to_bytes};
use laravel::cache::{self, Repository};
use laravel::config::Section;
use laravel::http::{Next, middleware};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{ApiSettings, HEADER_IDEMPOTENCY_KEY, HEADER_IDEMPOTENT_REPLAYED, fail};

/// The largest response body kept for a replay.
const MAX_STORED_BODY: usize = 1 << 20;

/// Replays a create sent again with the same `Idempotency-Key` and body (Stripe-style) instead of running it twice:
/// the first response comes back with `Idempotent-Replayed: true`. Requests without the header pass through. The
/// same key with another body answers 422; a request still running with the key answers 409. 5xx and 422 answers
/// are not stored, so the client may retry them. List it after the access-token middleware, so keys are scoped
/// per user.
#[middleware]
pub async fn idempotency(
    settings: Section<ApiSettings>,
    mut request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let key = request
        .header(HEADER_IDEMPOTENCY_KEY)
        .unwrap_or_default()
        .trim()
        .to_owned();
    if key.is_empty() || !matches!(request.method().as_str(), "POST" | "PUT" | "PATCH" | "DELETE") {
        return Ok(next.run(request).await);
    }
    if !is_valid_key(&key) {
        return Err(fail(
            422,
            "Kode pengaman permintaan tidak valid. Muat ulang halaman lalu coba lagi.",
        ));
    }

    request.load_input().await?;
    let body = request.content().map(|body| body.to_vec()).unwrap_or_default();
    let store = match &settings.idempotency_store {
        Some(name) if !name.is_empty() => cache::store(name)?,
        _ => cache::manager().default_store()?,
    };
    let cache_key = format!("idempotency:{}:{}", scope(&request), hash(&key));
    let signature = hash(&format!("{} {} {}", request.method(), request.path(), canonical(&body)));

    if let Some(replay) = stored(&store, &cache_key, &signature).await? {
        return Ok(replay);
    }

    let lock = store.lock(&format!("{cache_key}:lock"), settings.idempotency_lock);
    if !lock.acquire().await? {
        return Err(fail(
            409,
            "Permintaan yang sama sedang diproses. Tunggu sebentar lalu coba lagi.",
        ));
    }
    let result = run_once(&store, &cache_key, &signature, &settings, request, next).await;
    lock.release().await?;

    result
}

/// A response kept for replay.
#[derive(Serialize, Deserialize)]
struct StoredResponse {
    signature: String,
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

async fn run_once(
    store: &Repository,
    cache_key: &str,
    signature: &str,
    settings: &ApiSettings,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    if let Some(replay) = stored(store, cache_key, signature).await? {
        return Ok(replay);
    }

    let (parts, body) = next.run(request).await.into_http().into_parts();
    let body = to_bytes(body, usize::MAX)
        .await
        .map_err(|error| laravel::Error::msg(error.to_string()))?;
    let status = parts.status;

    let replayable = status.is_success() || status.is_redirection() || (status.is_client_error() && status != 422);
    if replayable && !body.is_empty() && body.len() <= MAX_STORED_BODY {
        let headers = parts
            .headers
            .iter()
            .filter(|(name, _)| !matches!(name.as_str(), "date" | "set-cookie"))
            .filter_map(|(name, value)| Some((name.to_string(), value.to_str().ok()?.to_owned())))
            .collect();
        let entry = StoredResponse {
            signature: signature.to_owned(),
            status: status.as_u16(),
            headers,
            body: body.to_vec(),
        };
        if let Err(error) = store.put(cache_key, &entry, settings.idempotency_lifetime).await {
            laravel::report(error);
        }
    }

    Ok(Response::from_http(laravel::axum::http::Response::from_parts(
        parts,
        Body::from(body),
    )))
}

/// The stored answer for this key, a 422 when the key was used for another body, or `None` when nothing is stored.
async fn stored(store: &Repository, cache_key: &str, signature: &str) -> laravel::Result<Option<Response>> {
    let Some(entry) = store.get::<StoredResponse>(cache_key).await? else {
        return Ok(None);
    };
    if entry.signature != signature {
        return Err(fail(
            422,
            "Kode pengaman permintaan ini sudah dipakai untuk data lain. Muat ulang halaman lalu coba lagi.",
        ));
    }

    let mut response = laravel::axum::http::Response::builder().status(entry.status);
    for (name, value) in &entry.headers {
        response = response.header(name, value);
    }
    let response = response
        .header(HEADER_IDEMPOTENT_REPLAYED, "true")
        .body(Body::from(entry.body))
        .map_err(|error| laravel::Error::msg(error.to_string()))?;

    Ok(Some(Response::from_http(response)))
}

fn is_valid_key(key: &str) -> bool {
    key.len() <= 255
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn scope(request: &Request) -> String {
    match laravel::context::get::<u64>("user_id") {
        Some(id) => format!("u:{id}"),
        None => format!("ip:{}", request.ip()),
    }
}

/// `body` with JSON object keys sorted, so the same input matches however its keys are ordered. A body that is
/// not JSON is used as it is.
fn canonical(body: &[u8]) -> String {
    match serde_json::from_slice::<Value>(body) {
        Ok(value) => sorted(value).to_string(),
        Err(_) => String::from_utf8_lossy(body).into_owned(),
    }
}

// serde_json keeps insertion order here (a dependency enables `preserve_order`), so sort the keys ourselves...
fn sorted(value: Value) -> Value {
    match value {
        Value::Object(object) => {
            let mut entries: Vec<_> = object.into_iter().collect();
            entries.sort_by(|(a, _), (b, _)| a.cmp(b));
            Value::Object(entries.into_iter().map(|(key, value)| (key, sorted(value))).collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect()),
        other => other,
    }
}

fn hash(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}
