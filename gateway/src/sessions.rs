//! `/sessions/join/<run_id>` WebSocket relay to the Mojo session server.

use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use poem::web::websocket::{Message, WebSocket};
use poem::web::Data;
use poem::{handler, Request};
use tokio::sync::Mutex;
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message as UpMsg};

use crate::state::GatewayState;

/// Parse viewer JSON control messages into agent inbox deliveries (Python `app.viewer_input`).
pub fn viewer_input(text: &str) -> Option<(String, String, Option<String>)> {
    let msg: serde_json::Value = serde_json::from_str(text).ok()?;
    let obj = msg.as_object()?;
    if obj.len() != 1 {
        return None;
    }
    let (kind, payload) = obj.iter().next()?;
    let payload = payload.as_object()?;
    match kind.as_str() {
        "ExecuteCommand" => {
            let cmd = payload.get("command")?.as_str()?;
            Some(("viewer command".into(), cmd.to_string(), None))
        }
        "SendAgentPrompt" => {
            let prompt = payload.get("prompt")?.as_str()?;
            let ack = payload
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            Some(("viewer prompt".into(), prompt.to_string(), ack))
        }
        "WriteToPty" => {
            let bytes = payload.get("bytes")?.as_array()?;
            let raw: Vec<u8> = bytes
                .iter()
                .filter_map(|b| b.as_i64().map(|n| (n & 0xff) as u8))
                .collect();
            let body = String::from_utf8_lossy(&raw).into_owned();
            if body.is_empty() {
                None
            } else {
                Some(("viewer pty input".into(), body, None))
            }
        }
        _ => None,
    }
}

fn upstream_url(req: &Request) -> String {
    let port = std::env::var("WARP_WS_PORT").unwrap_or_else(|_| "8082".into());
    let path = req.uri().path();
    let query = req
        .uri()
        .query()
        .map(|q| format!("?{q}"))
        .unwrap_or_default();
    format!("ws://127.0.0.1:{port}{path}{query}")
}

#[handler]
pub async fn relay_session(ws: WebSocket, req: &Request, state: Data<&GatewayState>) {
    let url = upstream_url(req);
    let run_id = req
        .uri()
        .path()
        .strip_prefix("/sessions/join/")
        .unwrap_or("")
        .to_string();

    let messages = state.messages.clone();
    let events = state.events.clone();

    let _upgrade = ws.on_upgrade(move |mut client| async move {
        let upstream = match connect_async(&url).await {
            Ok((stream, _)) => stream,
            Err(e) => {
                tracing::warn!(%url, %e, "session upstream connect failed");
                let _ = client.close().await;
                return;
            }
        };

        let (mut client_tx, mut client_rx) = client.split();
        let client_tx = Arc::new(Mutex::new(client_tx));
        let upstream = Arc::new(Mutex::new(upstream));
        let up_for_client = upstream.clone();
        let up_for_server = upstream.clone();
        let client_tx_ack = client_tx.clone();

        let client_to_up = async move {
            while let Some(Ok(msg)) = client_rx.next().await {
                match msg {
                    Message::Text(text) => {
                        if !run_id.is_empty() {
                            if let Some((subject, body, ack)) = viewer_input(&text) {
                                let sent = messages
                                    .send(std::slice::from_ref(&run_id), &subject, &body, "viewer")
                                    .await;
                                for m in &sent {
                                    events.notify_new_message(&m.to, &m.message_id).await;
                                }
                                tracing::info!(%run_id, %subject, "relay viewer-input");
                                if let Some(id) = ack {
                                    let ack_msg = serde_json::json!({"AgentPromptRequestInFlight": id})
                                        .to_string();
                                    let mut tx = client_tx_ack.lock().await;
                                    let _ = tx.send(Message::Text(ack_msg)).await;
                                }
                            }
                        }
                        let mut up = up_for_client.lock().await;
                        if up.send(UpMsg::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                    Message::Binary(bin) => {
                        let mut up = up_for_client.lock().await;
                        if up.send(UpMsg::Binary(bin.into())).await.is_err() {
                            break;
                        }
                    }
                    Message::Close(_) => break,
                    Message::Ping(bin) => {
                        let mut tx = client_tx_ack.lock().await;
                        let _ = tx.send(Message::Pong(bin)).await;
                    }
                    Message::Pong(_) => {}
                }
            }
        };

        let up_to_client = async move {
            loop {
                let next = {
                    let mut up = up_for_server.lock().await;
                    up.next().await
                };
                match next {
                    Some(Ok(UpMsg::Text(text))) => {
                        let mut tx = client_tx.lock().await;
                        if tx.send(Message::Text(text.to_string())).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(UpMsg::Binary(bin))) => {
                        let mut tx = client_tx.lock().await;
                        if tx.send(Message::Binary(bin.to_vec())).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(UpMsg::Close(_))) | None => break,
                    Some(Ok(UpMsg::Ping(bin))) => {
                        let mut up = up_for_server.lock().await;
                        let _ = up.send(UpMsg::Pong(bin)).await;
                    }
                    Some(Ok(UpMsg::Pong(_))) | Some(Ok(UpMsg::Frame(_))) => {}
                    Some(Err(_)) => break,
                }
            }
        };

        tokio::select! {
            _ = client_to_up => {},
            _ = up_to_client => {},
        }
        let mut up = upstream.lock().await;
        let _ = up.close(None).await;
    });
}