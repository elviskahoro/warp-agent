//! Agent inbox (`agent/messages`, harness pending-inputs). Mirrors Python `messages.py`.

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub message_id: String,
    pub to: String,
    pub sender_run_id: String,
    pub subject: String,
    pub body: String,
    pub sent_at: String,
    pub delivered_at: Option<String>,
    pub read_at: Option<String>,
}

#[derive(Clone)]
pub struct MessageStore {
    inner: Arc<Mutex<MessageStoreInner>>,
}

struct MessageStoreInner {
    file: Option<PathBuf>,
    items: Vec<Message>,
}

impl MessageStore {
    pub fn open() -> Self {
        let dir = std::env::var("WARP_DATA_DIR").ok().filter(|s| !s.is_empty());
        let file = dir.map(|d| PathBuf::from(d).join("messages.json"));
        let items = file
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self {
            inner: Arc::new(Mutex::new(MessageStoreInner { file, items })),
        }
    }

    pub async fn send(&self, to: &[String], subject: &str, body: &str, sender: &str) -> Vec<Message> {
        let mut g = self.inner.lock().await;
        let mut out = Vec::new();
        let now = now_rfc3339();
        for run_id in to {
            let m = Message {
                message_id: Uuid::new_v4().to_string(),
                to: run_id.clone(),
                sender_run_id: sender.to_string(),
                subject: subject.to_string(),
                body: body.to_string(),
                sent_at: now.clone(),
                delivered_at: None,
                read_at: None,
            };
            g.items.push(m.clone());
            out.push(m);
        }
        g.save();
        out
    }

    pub async fn for_run(
        &self,
        run_id: &str,
        unread_only: bool,
        since: Option<&str>,
        limit: usize,
    ) -> Vec<Message> {
        let g = self.inner.lock().await;
        g.items
            .iter()
            .filter(|m| {
                m.to == run_id
                    && (!unread_only || m.read_at.is_none())
                    && since.map(|s| m.sent_at.as_str() > s).unwrap_or(true)
            })
            .take(limit)
            .cloned()
            .collect()
    }

    pub async fn mark(&self, message_id: &str, field: &str) -> Option<Message> {
        let mut g = self.inner.lock().await;
        let m = g.items.iter_mut().find(|m| m.message_id == message_id)?;
        let mut changed = false;
        match field {
            "read_at" => {
                if m.read_at.is_none() {
                    let ts = now_rfc3339();
                    m.read_at = Some(ts.clone());
                    if m.delivered_at.is_none() {
                        m.delivered_at = Some(ts);
                    }
                    changed = true;
                }
            }
            "delivered_at" => {
                if m.delivered_at.is_none() {
                    m.delivered_at = Some(now_rfc3339());
                    changed = true;
                }
            }
            _ => return None,
        }
        let out = m.clone();
        if changed {
            g.save();
        }
        Some(out)
    }

    pub async fn pending(&self, run_id: &str, limit: usize) -> Vec<Value> {
        let g = self.inner.lock().await;
        g.items
            .iter()
            .filter(|m| m.to == run_id && m.delivered_at.is_none())
            .take(limit)
            .map(|m| {
                serde_json::json!({
                    "type": "message",
                    "id": m.message_id,
                    "sender_run_id": m.sender_run_id,
                    "subject": m.subject,
                    "body": m.body,
                    "sent_at": m.sent_at,
                })
            })
            .collect()
    }

    pub fn header(m: &Message) -> Value {
        serde_json::json!({
            "message_id": m.message_id,
            "sender_run_id": m.sender_run_id,
            "subject": m.subject,
            "sent_at": m.sent_at,
            "delivered_at": m.delivered_at,
            "read_at": m.read_at,
        })
    }
}

impl MessageStoreInner {
    fn save(&self) {
        if let Some(path) = &self.file {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(s) = serde_json::to_string(&self.items) {
                let _ = std::fs::write(path, s);
            }
        }
    }
}

fn now_rfc3339() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn message_flow_matches_python_gateway_test() {
        let store = MessageStore {
            inner: Arc::new(Mutex::new(MessageStoreInner {
                file: None,
                items: Vec::new(),
            })),
        };
        let sent = store.send(&["r2".into()], "hi", "body", "r1").await;
        let mid = sent[0].message_id.clone();
        assert_eq!(
            store.for_run("r2", false, None, 100).await[0].message_id,
            mid
        );
        assert!(store.for_run("r1", false, None, 100).await.is_empty());
        assert_eq!(store.pending("r2", 10).await[0]["type"], "message");
        store.mark(&mid, "delivered_at").await;
        assert!(store.pending("r2", 10).await.is_empty());
        store.mark(&mid, "read_at").await;
        assert!(store.for_run("r2", true, None, 100).await.is_empty());
    }
}