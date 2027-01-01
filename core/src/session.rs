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

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 15) as usize] as char);
    }
    out
}

/// Warp shell-integration DCS hook: ESC P $ d <hex(JSON)> ST (0x9c).
/// The viewer only completes a block when its PTY stream carries a Precmd
/// hook with completion metadata; plain output never finishes the block.
fn dcs_hook(json: &str) -> Vec<u8> {
    let mut out = vec![0x1bu8, b'P', b'$', b'd'];
    out.extend(hex_encode(json.as_bytes()).bytes());
    out.push(0x9c);
    out
}

fn pty_bytes_raw(bytes: &[u8]) -> String {
    let mut raw = Vec::new();
    let mut prev: u8 = 0;
    for &b in bytes {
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

fn pty_event(no: i32, raw: &[u8]) -> String {
    format!(
        r#"{{"OrderedTerminalEvent":{{"event_no":{no},"event_type":{{"PtyBytesRead":{{"bytes":{}}}}}}}}}"#,
        pty_bytes_raw(raw)
    )
}

/// Event layout mirrors a real sharer shell stream:
/// 0 setup-ended marker (first, so the output block is not wrapped into the
///   hidden setup-command group), 1 prompt-only Precmd, 2 started,
/// 3 preexec, 4.. output chunks, then on terminal state a completion
/// Precmd (this is what makes the viewer finish and render the block)
/// and CommandExecutionFinished.
fn ordered_event(no: i32, text: &str, prompt: &str, run_id: &str, phase: EventPhase) -> String {
    match phase {
        EventPhase::SetupEnded => {
            r#"{"OrderedTerminalEvent":{"event_no":0,"event_type":"CloudModeSetupPhaseEnded"}}"#
                .to_string()
        }
        EventPhase::Prompt => pty_event(
            no,
            &dcs_hook(r#"{"hook":"Precmd","value":{"pwd":"/","ps1":"$ ","ps1_is_encoded":false}}"#),
        ),
        EventPhase::Started => format!(
            r#"{{"OrderedTerminalEvent":{{"event_no":{no},"event_type":{{"CommandExecutionStarted":{{"participant_id":"sharer","ai_metadata":null}}}}}}}}"#
        ),
        EventPhase::Preexec => {
            let cmd = if prompt.is_empty() { text } else { prompt };
            let json = format!(
                r#"{{"hook":"Preexec","value":{{"command":"{}"}}}}"#,
                crate::jsonlite::escape(cmd)
            );
            pty_event(no, &dcs_hook(&json))
        }
        EventPhase::Chunk => pty_event(no, text.as_bytes()),
        EventPhase::Completion => {
            let json = format!(
                r#"{{"hook":"Precmd","value":{{"pwd":"/","exit_code":0,"next_block_id":"{run_id}-after"}}}}"#
            );
            pty_event(no, &dcs_hook(&json))
        }
        EventPhase::Finished => format!(
            r#"{{"OrderedTerminalEvent":{{"event_no":{no},"event_type":{{"CommandExecutionFinished":{{"next_block_id":"{run_id}-after"}}}}}}}}"#
        ),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EventPhase {
    SetupEnded,
    Prompt,
    Started,
    Preexec,
    Chunk,
    Completion,
    Finished,
}

fn phase_for(no: i32, term_len: usize, terminal: bool) -> EventPhase {
    let chunks_end = 4 + term_len as i32;
    match no {
        0 => EventPhase::SetupEnded,
        1 => EventPhase::Prompt,
        2 => EventPhase::Started,
        3 => EventPhase::Preexec,
        n if n < chunks_end => EventPhase::Chunk,
        n if terminal && n == chunks_end => EventPhase::Completion,
        _ => EventPhase::Finished,
    }
}

fn total_events(term_len: usize, terminal: bool) -> i32 {
    4 + term_len as i32 + if terminal { 2 } else { 0 }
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
                    let phase = phase_for(n, term_len, terminal);
                    let text = if phase == EventPhase::Chunk {
                        g.runs[i].term[(n - 4) as usize].as_str()
                    } else {
                        ""
                    };
                    let prompt = g.runs[i].prompt.clone();
                    to_send.push(ordered_event(n, text, &prompt, &run_id, phase));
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

#[cfg(test)]
mod tests {
    use super::*;

    // Decode our literals-only LZ4 block (4-byte LE size, then one token
    // sequence) back to the raw PTY bytes.
    fn decode_pty_event(event: &str) -> Vec<u8> {
        let start = event.find("\"bytes\":[").unwrap() + "\"bytes\":[".len();
        let end = event.find(']').unwrap();
        let nums: Vec<u8> = event[start..end]
            .split(',')
            .map(|s| s.parse().unwrap())
            .collect();
        let size = u32::from_le_bytes(nums[0..4].try_into().unwrap()) as usize;
        let mut pos = 4;
        let token = nums[pos];
        pos += 1;
        let mut lit_len = (token >> 4) as usize;
        if lit_len == 15 {
            loop {
                let b = nums[pos] as usize;
                pos += 1;
                lit_len += b;
                if b < 255 {
                    break;
                }
            }
        }
        assert_eq!(lit_len, size);
        nums[pos..pos + lit_len].to_vec()
    }

    fn dcs_json(raw: &[u8]) -> String {
        assert_eq!(&raw[0..4], b"\x1bP$d");
        assert_eq!(raw[raw.len() - 1], 0x9c);
        let hex = std::str::from_utf8(&raw[4..raw.len() - 1]).unwrap();
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn terminal_stream_carries_lifecycle_hooks() {
        let phases: Vec<EventPhase> = (0..total_events(2, true))
            .map(|n| phase_for(n, 2, true))
            .collect();
        assert_eq!(
            phases,
            [
                EventPhase::SetupEnded,
                EventPhase::Prompt,
                EventPhase::Started,
                EventPhase::Preexec,
                EventPhase::Chunk,
                EventPhase::Chunk,
                EventPhase::Completion,
                EventPhase::Finished,
            ]
        );

        let prompt = ordered_event(1, "", "", "r1", EventPhase::Prompt);
        let json = dcs_json(&decode_pty_event(&prompt));
        assert!(json.contains(r#""hook":"Precmd""#), "{json}");
        assert!(!json.contains("exit_code"), "{json}");

        let preexec = ordered_event(3, "", "echo \"hi\"", "r1", EventPhase::Preexec);
        let json = dcs_json(&decode_pty_event(&preexec));
        assert!(json.contains(r#""hook":"Preexec""#), "{json}");
        assert!(json.contains(r#"echo \"hi\""#), "{json}");

        let completion = ordered_event(6, "", "", "r1", EventPhase::Completion);
        let json = dcs_json(&decode_pty_event(&completion));
        assert!(json.contains(r#""hook":"Precmd""#), "{json}");
        assert!(json.contains(r#""exit_code":0"#), "{json}");
        assert!(json.contains(r#""next_block_id":"r1-after""#), "{json}");

        let finished = ordered_event(7, "", "", "r1", EventPhase::Finished);
        assert!(finished.contains("CommandExecutionFinished"), "{finished}");
    }

    #[test]
    fn non_terminal_stream_has_no_completion() {
        assert_eq!(total_events(1, false), 5);
        assert_eq!(phase_for(4, 1, false), EventPhase::Chunk);
    }
}