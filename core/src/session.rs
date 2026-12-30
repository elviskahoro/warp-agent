//! Session-sharing WebSocket server (`/sessions/join/<run_id>`).

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, State, WebSocketUpgrade};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use futures_util::StreamExt;
use tokio::sync::Mutex;

use crate::runs::RunStore;

pub type SharedStore = Arc<Mutex<RunStore>>;

fn pty_bytes(text: &str) -> String {
    let mut raw = Vec::new();
    let mut prev: u8 = 0;
    for b in text.bytes() {
        if b == b'\n' && prev != b'\r' {
            raw.push(b'\r');
        }
        raw.push(b);
        prev = b;
    }
    let n = raw.len();
    let mut enc = Vec::new();
    enc.push((n & 255) as u8);
    enc.push(((n >> 8) & 255) as u8);
    enc.push(((n >> 16) & 255) as u8);
    enc.push(((n >> 24) & 255) as u8);
    if n < 15 {
        enc.push((n << 4) as u8);
    } else {
        enc.push(0xF0);
        let mut rem = n - 15;
        while rem >= 255 {
            enc.push(255);
            rem -= 255;
        }
        enc.push(rem as u8);
    }
    enc.extend(raw);
    let nums: Vec<String> = enc.iter().map(|b| b.to_string()).collect();
    format!("[{}]", nums.join(","))
}

fn ordered_event(no: i32, text: &str, run_id: &str, finished: bool) -> String {
    if no == 0 {
        return r#"{"OrderedTerminalEvent":{"event_no":0,"event_type":"CloudModeSetupPhaseEnded"}}"#
            .to_string();
    }
    if no == 1 {
        return r#"{"OrderedTerminalEvent":{"event_no":1,"event_type":{"CommandExecutionStarted":{"participant_id":"sharer","ai_metadata":null}}}}"#
            .to_string();
    }
    if finished {
        return format!(
            r#"{{"OrderedTerminalEvent":{{"event_no":{no},"event_type":{{"CommandExecutionFinished":{{"next_block_id":"{run_id}-after"}}}}}}}}"#
        );
    }
    format!(
        r#"{{"OrderedTerminalEvent":{{"event_no":{no},"event_type":{{"PtyBytesRead":{{"bytes":{}}}}}}}}}"#,
        pty_bytes(text)
    )
}

fn total_events(term_len: usize, terminal: bool) -> i32 {
    2 + term_len as i32 + if terminal { 1 } else { 0 }
}

fn joined_message(run_id: &str, latest_event_no: i32) -> String {
    format!(
        concat!(
            r#"{{"JoinedSuccessfully":{{"scrollback":{{"blocks":[],"is_alt_screen_active":false}},"#,
            r#""active_prompt":"PS1","latest_event_no":{latest},"window_size":{{"num_rows":40,"num_cols":120}},"#,
            r#""participant_list":{{"sharer":{{"info":{{"id":"sharer","profile_data":{{"firebase_uid":"agent","display_name":"Agent","photo_url":null,"email":null,"input_replica_id":"agent"}},"selection":"None"}}}},"viewers":[],"present_viewers":[],"absent_viewers":[],"guests":[],"pending_guests":[]}},"#,
            r#""viewer_id":"viewer","viewer_firebase_uid":"viewer","init_block_id":"init","input_replica_id":"viewer","universal_developer_input_context":null,"#,
            r#""source_type":"AmbientAgent","detailed_source_type":{{"AmbientAgent":{{"task_id":"{run_id}"}}}},"source_task_id":"{run_id}"}}}}"#
        ),
        latest = latest_event_no,
        run_id = run_id
    )
}

pub fn session_router(store: SharedStore) -> Router {
    Router::new()
        .route("/sessions/join/{run_id}", get(session_ws))
        .with_state(store)
}

async fn session_ws(
    ws: WebSocketUpgrade,
    Path(run_id): Path<String>,
    State(store): State<SharedStore>,
) -> impl IntoResponse {
    {
        let g = store.lock().await;
        if g.find(&run_id).is_none() {
            return (axum::http::StatusCode::NOT_FOUND, "not found").into_response();
        }
    }
    ws.on_upgrade(move |socket| handle_session(socket, store, run_id))
}

async fn handle_session(mut socket: WebSocket, store: SharedStore, run_id: String) {
    let mut joined = false;
    let mut next_event: i32 = 0;

    loop {
        if joined {
            let mut to_send = Vec::new();
            {
                let g = store.lock().await;
                let Some(i) = g.find(&run_id) else {
                    break;
                };
                let term_len = g.runs[i].term.len();
                let terminal = g.runs[i].is_terminal();
                let total = total_events(term_len, terminal);
                while next_event < total {
                    let n = next_event;
                    let finished = terminal && n == total - 1;
                    let text = if n >= 2 && !finished {
                        g.runs[i].term[(n - 2) as usize].as_str()
                    } else {
                        ""
                    };
                    to_send.push(ordered_event(n, text, &run_id, finished));
                    next_event += 1;
                }
            }
            for msg in to_send {
                if socket.send(Message::Text(msg.into())).await.is_err() {
                    return;
                }
            }
        }

        let msg = tokio::time::timeout(std::time::Duration::from_millis(100), socket.next()).await;
        let Ok(Some(Ok(msg))) = msg else {
            if joined {
                continue;
            }
            if msg.is_err() {
                break;
            }
            continue;
        };

        match msg {
            Message::Text(text) => {
                if text.starts_with("{\"Initialize\"") && !joined {
                    let mut last = 0;
                    if let Some(at) = text.find("\"last_received_event_no\":") {
                        let j = at + "\"last_received_event_no\":".len();
                        let num: String = text[j..]
                            .chars()
                            .take_while(|c| c.is_ascii_digit())
                            .collect();
                        if let Ok(n) = num.parse::<i32>() {
                            last = n + 1;
                        }
                    }
                    let latest = {
                        let g = store.lock().await;
                        let Some(i) = g.find(&run_id) else {
                            return;
                        };
                        total_events(g.runs[i].term.len(), g.runs[i].is_terminal()) - 1
                    };
                    let joined_msg = joined_message(&run_id, latest);
                    if socket.send(Message::Text(joined_msg.into())).await.is_err() {
                        return;
                    }
                    joined = true;
                    next_event = last;
                } else if text.starts_with("{\"Ping\"") {
                    let pong = format!("{{\"Pong\"{}", &text[7..]);
                    let _ = socket.send(Message::Text(pong.into())).await;
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
}