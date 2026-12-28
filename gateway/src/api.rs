//! Gateway-owned REST routes (not proxied to Mojo).

use std::collections::HashSet;
use std::convert::Infallible;
use std::time::Duration;

use async_stream::stream;
use futures_util::StreamExt;
use poem::http::{header, StatusCode};
use poem::web::{Data, Json, Path, Query};
use poem::{handler, Body, Request, Response, Result};
use serde::Deserialize;

use crate::auth;
use crate::events::{self, EventLog};
use crate::messages::MessageStore;
use crate::state::GatewayState;

#[derive(Deserialize)]
pub struct SendBody {
    pub to: Vec<String>,
    pub subject: String,
    pub body: String,
    pub sender_run_id: String,
}

#[derive(Deserialize)]
pub struct DeliveredBody {
    pub message_ids: Vec<String>,
}

#[derive(Deserialize, Default)]
pub struct ListQuery {
    pub unread_only: Option<bool>,
    pub since: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Deserialize, Default)]
pub struct StreamQuery {
    pub since: Option<String>,
    #[serde(default)]
    pub run_ids: Vec<String>,
    #[serde(default, rename = "run_ids[]")]
    pub run_ids_bracket: Vec<String>,
    pub ancestor_run_id: Option<String>,
}

fn unauthorized(req: &Request) -> Response {
    auth::log_request(
        req.method().as_str(),
        req.uri().path(),
        "",
        req.headers()
            .get("authorization")
            .and_then(|v| v.to_str().ok()),
        401,
    );
    Response::builder()
        .status(StatusCode::UNAUTHORIZED)
        .body(Body::from(r#"{"error":"unauthorized"}"#))
}

#[handler]
pub async fn messages_send(
    req: &Request,
    state: Data<&GatewayState>,
    body: Json<SendBody>,
) -> Result<Response> {
    if !auth::authorized(req.headers()) {
        return Ok(unauthorized(req));
    }
    let sent = state
        .messages
        .send(&body.to, &body.subject, &body.body, &body.sender_run_id)
        .await;
    for m in &sent {
        state
            .events
            .notify_new_message(&m.to, &m.message_id)
            .await;
    }
    auth::log_request(
        req.method().as_str(),
        req.uri().path(),
        "",
        req.headers()
            .get("authorization")
            .and_then(|v| v.to_str().ok()),
        200,
    );
    let ids: Vec<_> = sent.iter().map(|m| m.message_id.clone()).collect();
    Ok(Response::builder()
        .status(StatusCode::OK)
        .content_type("application/json")
        .body(Body::from(serde_json::json!({"message_ids": ids}).to_string())))
}

#[handler]
pub async fn messages_list(
    req: &Request,
    Path(run_id): Path<String>,
    Query(q): Query<ListQuery>,
    state: Data<&GatewayState>,
) -> Result<Response> {
    if !auth::authorized(req.headers()) {
        return Ok(unauthorized(req));
    }
    let ms = state
        .messages
        .for_run(
            &run_id,
            q.unread_only.unwrap_or(false),
            q.since.as_deref(),
            q.limit.unwrap_or(100),
        )
        .await;
    let headers: Vec<_> = ms.iter().map(MessageStore::header).collect();
    auth::log_request(
        req.method().as_str(),
        req.uri().path(),
        "",
        req.headers()
            .get("authorization")
            .and_then(|v| v.to_str().ok()),
        200,
    );
    Ok(Response::builder()
        .status(StatusCode::OK)
        .content_type("application/json")
        .body(Body::from(serde_json::to_string(&headers).unwrap())))
}

#[handler]
pub async fn messages_mark(
    req: &Request,
    Path((message_id, action)): Path<(String, String)>,
    state: Data<&GatewayState>,
) -> Result<Response> {
    if !auth::authorized(req.headers()) {
        return Ok(unauthorized(req));
    }
    let field = match action.as_str() {
        "read" => "read_at",
        "delivered" => "delivered_at",
        _ => {
            return Ok(Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Body::from(r#"{"error":"unknown action"}"#)));
        }
    };
    let Some(m) = state.messages.mark(&message_id, field).await else {
        auth::log_request(
            req.method().as_str(),
            req.uri().path(),
            "",
            req.headers()
                .get("authorization")
                .and_then(|v| v.to_str().ok()),
            404,
        );
        return Ok(Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Body::from(r#"{"error":"message not found"}"#)));
    };
    let body = serde_json::json!({
        "message_id": m.message_id,
        "sender_run_id": m.sender_run_id,
        "subject": m.subject,
        "body": m.body,
        "sent_at": m.sent_at,
        "delivered_at": m.delivered_at,
        "read_at": m.read_at,
    });
    auth::log_request(
        req.method().as_str(),
        req.uri().path(),
        "",
        req.headers()
            .get("authorization")
            .and_then(|v| v.to_str().ok()),
        200,
    );
    Ok(Response::builder()
        .status(StatusCode::OK)
        .content_type("application/json")
        .body(Body::from(body.to_string())))
}

#[handler]
pub async fn pending_inputs(req: &Request, state: Data<&GatewayState>) -> Result<Response> {
    if !auth::authorized(req.headers()) {
        return Ok(unauthorized(req));
    }
    let run_id = req
        .headers()
        .get("x-warp-cloud-agent-id")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let limit: usize = req
        .uri()
        .query()
        .and_then(|q| {
            q.split('&')
                .find_map(|p| p.strip_prefix("limit=").map(str::to_string))
        })
        .and_then(|s| s.parse().ok())
        .unwrap_or(50);
    let items = state.messages.pending(run_id, limit).await;
    auth::log_request(
        req.method().as_str(),
        req.uri().path(),
        "",
        req.headers()
            .get("authorization")
            .and_then(|v| v.to_str().ok()),
        200,
    );
    Ok(Response::builder()
        .status(StatusCode::OK)
        .content_type("application/json")
        .body(Body::from(
            serde_json::json!({"items": items}).to_string(),
        )))
}

#[handler]
pub async fn inputs_delivered(
    req: &Request,
    state: Data<&GatewayState>,
    body: Json<DeliveredBody>,
) -> Result<Response> {
    if !auth::authorized(req.headers()) {
        return Ok(unauthorized(req));
    }
    for mid in &body.message_ids {
        state.messages.mark(mid, "delivered_at").await;
    }
    auth::log_request(
        req.method().as_str(),
        req.uri().path(),
        "",
        req.headers()
            .get("authorization")
            .and_then(|v| v.to_str().ok()),
        200,
    );
    Ok(Response::builder()
        .status(StatusCode::OK)
        .content_type("application/json")
        .body(Body::from("{}")))
}

#[handler]
pub async fn event_stream(
    req: &Request,
    Query(q): Query<StreamQuery>,
    state: Data<&GatewayState>,
) -> Result<Response> {
    if !auth::authorized(req.headers()) {
        return Ok(unauthorized(req));
    }
    let mut run_ids: HashSet<String> = q.run_ids.into_iter().chain(q.run_ids_bracket).collect();
    if let Some(a) = q.ancestor_run_id {
        run_ids.insert(a);
    }
    let since: u64 = q.since.unwrap_or_default().parse().unwrap_or(0);
    let events = state.events.clone();

    auth::log_request(
        req.method().as_str(),
        req.uri().path(),
        "",
        req.headers()
            .get("authorization")
            .and_then(|v| v.to_str().ok()),
        200,
    );

    let body = Body::from_bytes_stream(
        stream! {
            yield Ok::<_, Infallible>(bytes::Bytes::from_static(b": connected\n\n"));
            let mut cursor = since;
            let mut idle = 0u32;
            loop {
                events.refresh().await;
                let batch = events.events_after(cursor).await;
                let filtered = events::filter_events(batch, &run_ids);
                let mut sent = false;
                for e in filtered {
                    cursor = e.sequence;
                    sent = true;
                    let line = format!("data: {}\n\n", serde_json::to_string(&e).unwrap_or_default());
                    yield Ok(bytes::Bytes::from(line));
                }
                if sent {
                    idle = 0;
                } else {
                    idle += 1;
                    if idle >= 15 {
                        idle = 0;
                        yield Ok(bytes::Bytes::from_static(b": keepalive\n\n"));
                    }
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
        .map(|r| r.map_err(std::io::Error::other)),
    );

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .header("x-accel-buffering", "no")
        .body(body))
}