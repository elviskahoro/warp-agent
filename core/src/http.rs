//! HTTP `/api/v1` handler (axum).

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;

use crate::router::route;
use crate::ServerState;

pub fn authorized(headers: &HeaderMap, token: &str) -> bool {
    if token.is_empty() {
        return true;
    }
    let Some(auth) = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    auth == format!("Bearer {token}") || auth == format!("Bearer wk-{token}")
}

pub fn http_router(state: Arc<ServerState>) -> Router {
    Router::new()
        .route("/api/v1/{*path}", any(api_v1))
        .route("/health", axum::routing::get(|| async { "ok" }))
        .with_state(state)
}

async fn api_v1(
    State(state): State<Arc<ServerState>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !authorized(&headers, &state.token) {
        return (
            StatusCode::UNAUTHORIZED,
            axum::Json(serde_json::json!({"error": "unauthorized"})),
        )
            .into_response();
    }
    let agent_id = headers
        .get("x-warp-cloud-agent-id")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let path = uri.path().to_string();
    let body = String::from_utf8_lossy(&body).into_owned();
    let mut dispatcher = state.dispatcher.lock().await;
    let mut store = state.store.lock().await;
    dispatcher.reap(&mut store);
    let reply = route(
        &mut store,
        dispatcher.as_mut(),
        method.as_str(),
        &path,
        &body,
        &agent_id,
    );
    (
        StatusCode::from_u16(reply.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        reply.body,
    )
        .into_response()
}