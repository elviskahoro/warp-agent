//! SSE `agent/events/stream` (Python `events.py`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tokio::sync::Mutex;

use crate::proxy::ProxyState;

const KIND: &[(&str, &str)] = &[
    ("INPROGRESS", "run_in_progress"),
    ("SUCCEEDED", "run_succeeded"),
    ("FAILED", "run_failed"),
    ("CANCELLED", "run_cancelled"),
];

#[derive(Clone, Serialize)]
pub struct RunEvent {
    pub event_type: String,
    pub run_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ref_id: Option<String>,
    pub execution_id: Option<String>,
    pub occurred_at: String,
    pub sequence: u64,
}

#[derive(Clone)]
pub struct EventLog {
    inner: Arc<Mutex<EventLogInner>>,
    proxy: ProxyState,
}

struct EventLogInner {
    events: Vec<RunEvent>,
    seq: u64,
    last_state: HashMap<String, String>,
    last_refresh: std::time::Instant,
}

impl EventLog {
    pub fn new(proxy: ProxyState) -> Self {
        let seq = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        Self {
            proxy,
            inner: Arc::new(Mutex::new(EventLogInner {
                events: Vec::new(),
                seq,
                last_state: HashMap::new(),
                last_refresh: std::time::Instant::now()
                    .checked_sub(Duration::from_secs(60))
                    .unwrap_or_else(std::time::Instant::now),
            })),
        }
    }

    pub async fn notify_new_message(&self, run_id: &str, message_id: &str) {
        let mut g = self.inner.lock().await;
        g.emit(run_id, "new_message", Some(message_id.to_string()));
    }

    pub async fn refresh(&self) {
        let mut g = self.inner.lock().await;
        if g.last_refresh.elapsed() < Duration::from_millis(500) {
            return;
        }
        g.last_refresh = std::time::Instant::now();
        drop(g);
        let Ok(runs) = fetch_runs(&self.proxy).await else {
            return;
        };
        let mut g = self.inner.lock().await;
        g.observe(runs);
    }

    pub async fn events_after(&self, since: u64) -> Vec<RunEvent> {
        let g = self.inner.lock().await;
        g.events
            .iter()
            .filter(|e| e.sequence > since)
            .cloned()
            .collect()
    }
}

impl EventLogInner {
    fn emit(&mut self, run_id: &str, kind: &str, ref_id: Option<String>) {
        self.seq += 1;
        self.events.push(RunEvent {
            event_type: kind.to_string(),
            run_id: run_id.to_string(),
            ref_id,
            execution_id: None,
            occurred_at: now_rfc3339(),
            sequence: self.seq,
        });
    }

    fn observe(&mut self, runs: Vec<RunRow>) {
        for r in runs {
            let rid = r.run_id.clone();
            let state = r.state.clone();
            let prev = self.last_state.get(&rid).cloned();
            if prev.is_none() {
                if let Some(parent) = r.parent_run_id.as_ref() {
                    self.emit(parent, "child_agent_started", Some(rid.clone()));
                }
            }
            if prev.as_deref() == Some(state.as_str()) {
                continue;
            }
            let first = prev.is_none();
            self.last_state.insert(rid.clone(), state.clone());
            if matches!(state.as_str(), "SUCCEEDED" | "FAILED" | "CANCELLED") && first {
                self.emit(&rid, "run_in_progress", None);
            }
            if let Some((_, kind)) = KIND.iter().find(|(s, _)| *s == state) {
                self.emit(&rid, kind, None);
            }
        }
    }
}

#[derive(Debug, serde::Deserialize)]
struct RunsResponse {
    runs: Vec<RunRow>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct RunRow {
    pub run_id: String,
    pub state: String,
    #[serde(default)]
    pub parent_run_id: Option<String>,
}

#[doc(hidden)]
impl EventLog {
    pub async fn observe_runs_for_test(&self, runs: Vec<RunRow>) {
        let mut g = self.inner.lock().await;
        g.observe(runs);
    }

    pub async fn events_snapshot(&self) -> Vec<RunEvent> {
        let g = self.inner.lock().await;
        g.events.clone()
    }
}

async fn fetch_runs(proxy: &ProxyState) -> Result<Vec<RunRow>, reqwest::Error> {
    let url = format!("{}/api/v1/agent/runs", proxy.core_url.trim_end_matches('/'));
    let token = std::env::var("WARP_SERVER_TOKEN").unwrap_or_default();
    let resp = proxy
        .client
        .get(url)
        .header("authorization", format!("Bearer {token}"))
        .send()
        .await?;
    let body: RunsResponse = resp.json().await?;
    Ok(body.runs)
}

fn now_rfc3339() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proxy::ProxyState;
    use reqwest::Client;

    fn empty_log() -> EventLog {
        EventLog::new(ProxyState {
            client: Client::new(),
            core_url: "http://127.0.0.1:9".into(),
        })
    }

    #[tokio::test]
    async fn event_log_turns_state_changes_into_events() {
        let log = empty_log();
        log.observe_runs_for_test(vec![RunRow {
            run_id: "a".into(),
            state: "QUEUED".into(),
            parent_run_id: None,
        }])
        .await;
        assert!(log.events_snapshot().await.is_empty());
        log.observe_runs_for_test(vec![RunRow {
            run_id: "a".into(),
            state: "INPROGRESS".into(),
            parent_run_id: None,
        }])
        .await;
        log.observe_runs_for_test(vec![
            RunRow {
                run_id: "a".into(),
                state: "SUCCEEDED".into(),
                parent_run_id: None,
            },
            RunRow {
                run_id: "b".into(),
                state: "FAILED".into(),
                parent_run_id: None,
            },
        ])
        .await;
        let events = log.events_snapshot().await;
        let kinds: Vec<_> = events
            .iter()
            .map(|e| (e.run_id.as_str(), e.event_type.as_str()))
            .collect();
        assert_eq!(
            kinds,
            [
                ("a", "run_in_progress"),
                ("a", "run_succeeded"),
                ("b", "run_in_progress"),
                ("b", "run_failed")
            ]
        );
        let seqs: Vec<_> = events.iter().map(|e| e.sequence).collect();
        assert_eq!(seqs.len(), 4);
        assert!(seqs.windows(2).all(|w| w[0] < w[1]));
    }

    #[tokio::test]
    async fn child_started_event() {
        let log = empty_log();
        log.observe_runs_for_test(vec![RunRow {
            run_id: "kid".into(),
            state: "QUEUED".into(),
            parent_run_id: Some("p".into()),
        }])
        .await;
        let events = log.events_snapshot().await;
        assert_eq!(
            events
                .iter()
                .map(|e| (e.run_id.as_str(), e.event_type.as_str(), e.ref_id.as_deref()))
                .collect::<Vec<_>>(),
            vec![("p", "child_agent_started", Some("kid"))]
        );
    }
}

pub fn filter_events(events: Vec<RunEvent>, run_ids: &HashSet<String>) -> Vec<RunEvent> {
    if run_ids.is_empty() {
        return events;
    }
    events
        .into_iter()
        .filter(|e| run_ids.contains(&e.run_id))
        .collect()
}