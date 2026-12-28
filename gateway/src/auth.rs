//! Bearer token check (plain and `wk-` prefixed), matching Python `app.authorized`.

use poem::http::header::AUTHORIZATION;

pub fn authorized(headers: &poem::http::HeaderMap) -> bool {
    let token = std::env::var("WARP_SERVER_TOKEN").unwrap_or_default();
    if token.is_empty() {
        return false;
    }
    let Some(auth) = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let prefixes = ["Bearer ", "Bearer wk-"];
    prefixes.iter().any(|p| {
        auth.strip_prefix(p)
            .is_some_and(|got| constant_time_eq(got.as_bytes(), token.as_bytes()))
    })
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Log method/path/status without token material (scheme + length only).
pub fn log_request(method: &str, path: &str, op: &str, auth_header: Option<&str>, status: u16) {
    let (scheme, len) = auth_header.map_or(("none", 0), |h| {
        let token = h.strip_prefix("Bearer ").unwrap_or("");
        ("Bearer", token.len())
    });
    tracing::info!(
        target: "warp_gateway",
        %method,
        %path,
        %op,
        auth = %scheme,
        token_len = len,
        %status
    );
}