use std::net::IpAddr;

use laravel::config::Section;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use super::{ApiSettings, HEADER_API_KEY, HEADER_IDEMPOTENCY_KEY, HEADER_IDEMPOTENT_REPLAYED, fail};

/// The request headers browsers may send cross-origin.
const CORS_ALLOWED_HEADERS: &str = "content-type, accept, authorization, x-requested-with";

/// Adds the browser hardening headers to every response, keeping any a handler set itself.
#[middleware]
pub async fn security_headers(settings: Section<ApiSettings>, request: Request, next: Next) -> Response {
    let secure = laravel::config().app.env.is_production() || request.url().starts_with("https://");
    let mut response = next.run(request).await;

    let mut headers = vec![
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "strict-origin-when-cross-origin"),
        (
            "permissions-policy",
            "camera=(), microphone=(), geolocation=(), payment=()",
        ),
    ];
    if settings.hsts && secure {
        headers.push(("strict-transport-security", "max-age=31536000; includeSubDomains"));
    }
    for (name, value) in headers {
        if !response.headers().contains_key(name) {
            response
                .headers_mut()
                .insert(name, value.parse().expect("a valid header value"));
        }
    }

    response
}

/// Answers only the configured hosts when the list is set. Requests from inside the container (the healthcheck)
/// pass: the remote address is the TCP peer, not a header.
#[middleware]
pub async fn trusted_host(settings: Section<ApiSettings>, request: Request, next: Next) -> laravel::Result<Response> {
    let hosts = &settings.trusted_hosts;
    if hosts.is_empty() || is_loopback(request.ip()) {
        return Ok(next.run(request).await);
    }

    let host = request.host().split(':').next().unwrap_or_default().to_lowercase();
    let trusted = hosts
        .iter()
        .map(|trusted| trusted.trim().to_lowercase())
        .any(|trusted| {
            trusted == host
                || trusted
                    .strip_prefix('*')
                    .is_some_and(|suffix| suffix.starts_with('.') && host.ends_with(suffix))
        });
    if !trusted {
        return Err(fail(400, "Alamat yang dibuka tidak dikenali."));
    }

    Ok(next.run(request).await)
}

/// Answers CORS in place of Laravel's `HandleCors` and refuses browser requests from origins outside the allowed
/// list.
#[middleware]
pub async fn cors_origin(settings: Section<ApiSettings>, request: Request, next: Next) -> laravel::Result<Response> {
    // No Origin header means a same-origin call, a server (such as a DOKU webhook) or a native app, none of which
    // CORS protects against; the app key and bearer token guard those...
    let Some(origin) = request.header("origin").map(|origin| origin.trim().to_owned()) else {
        return Ok(next.run(request).await);
    };
    if !settings.allowed_origins.iter().any(|allowed| allowed.trim() == origin) {
        return Err(fail(403, "Permintaan dari situs ini tidak diizinkan."));
    }

    let response = if request.method() == "OPTIONS" {
        StatusCode::NO_CONTENT.into_response()
    } else {
        next.run(request).await
    };

    Ok(response.with_headers([
        ("access-control-allow-origin", origin.as_str()),
        ("access-control-allow-methods", "GET, POST, PUT, PATCH, DELETE, OPTIONS"),
        (
            "access-control-allow-headers",
            &format!("{CORS_ALLOWED_HEADERS}, {HEADER_API_KEY}, {HEADER_IDEMPOTENCY_KEY}"),
        ),
        ("access-control-expose-headers", HEADER_IDEMPOTENT_REPLAYED),
        ("access-control-max-age", "600"),
        ("vary", "Origin"),
    ]))
}

fn is_loopback(ip: IpAddr) -> bool {
    ip.is_loopback()
}
