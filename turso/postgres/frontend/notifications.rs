//! PostgreSQL `LISTEN` / `NOTIFY` / `pg_notify` for cross-session wakeups (DBOS).
//!
//! Notifications are process-wide: any session can `NOTIFY`, and every other
//! session that `LISTEN`s on that channel receives a wire `NotificationResponse`
//! when connected through `tursopg`.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use parking_lot::Mutex as ParkingMutex;
use tokio::sync::mpsc;

use turso_core::Connection;

use crate::error::sqlstate_error;
use crate::session::session_state;
use crate::Result;
use turso_pg_catalog::errcodes::ERRCODE_INVALID_PARAMETER_VALUE;

const CHANNEL_NAME_LIMIT: usize = 63;
const PAYLOAD_LIMIT: usize = 8000;

static NEXT_BACKEND_PID: AtomicI32 = AtomicI32::new(10_000);
static HUB: LazyLock<Mutex<NotifyHub>> = LazyLock::new(|| Mutex::new(NotifyHub::default()));

type WireSender = mpsc::UnboundedSender<WireNotification>;

#[derive(Clone, Debug)]
pub struct WireNotification {
    pub pid: i32,
    pub channel: Arc<str>,
    pub payload: Arc<str>,
}

#[derive(Default)]
struct NotifyHub {
    sessions: HashMap<u64, Arc<NotifySessionInner>>,
    /// channel name (as stored) -> sessions listening
    listeners: HashMap<Arc<str>, HashSet<u64>>,
    next_session_id: u64,
}

struct NotifySessionInner {
    id: u64,
    pid: i32,
    listening: ParkingMutex<HashSet<Arc<str>>>,
    wire_tx: ParkingMutex<Option<WireSender>>,
}

impl Default for NotifySession {
    fn default() -> Self {
        Self::new()
    }
}

/// Per-connection notification state, stored in [`crate::settings::PgSessionState`].
#[derive(Clone)]
pub(crate) struct NotifySession {
    inner: Arc<NotifySessionInner>,
}

impl std::fmt::Debug for NotifySession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NotifySession")
            .field("pid", &self.inner.pid)
            .finish_non_exhaustive()
    }
}

impl NotifySession {
    pub(crate) fn new() -> Self {
        let id = {
            let mut hub = HUB.lock().unwrap();
            hub.next_session_id += 1;
            hub.next_session_id
        };
        let pid = NEXT_BACKEND_PID.fetch_add(1, Ordering::Relaxed);
        let inner = Arc::new(NotifySessionInner {
            id,
            pid,
            listening: ParkingMutex::new(HashSet::new()),
            wire_tx: ParkingMutex::new(None),
        });
        HUB.lock().unwrap().sessions.insert(id, inner.clone());
        Self { inner }
    }

    pub(crate) fn pid(&self) -> i32 {
        self.inner.pid
    }

    pub(crate) fn set_wire_sender(&self, tx: WireSender) {
        *self.inner.wire_tx.lock() = Some(tx);
    }

    pub(crate) fn clear_wire_sender(&self) {
        *self.inner.wire_tx.lock() = None;
    }

    pub(crate) fn listen(&self, channel: &str) -> Result<()> {
        let channel = validate_channel(channel)?;
        let channel: Arc<str> = Arc::from(channel);
        let mut listening = self.inner.listening.lock();
        if !listening.insert(channel.clone()) {
            return Ok(());
        }
        let mut hub = HUB.lock().unwrap();
        hub.listeners
            .entry(channel)
            .or_default()
            .insert(self.inner.id);
        Ok(())
    }

    pub(crate) fn unlisten(&self, channel: Option<&str>) -> Result<()> {
        if let Some(channel) = channel {
            let channel = validate_channel(channel)?;
            self.unlisten_channel(&Arc::from(channel));
        } else {
            let channels: Vec<Arc<str>> = self.inner.listening.lock().drain().collect();
            for channel in channels {
                self.unlisten_channel(&channel);
            }
        }
        Ok(())
    }

    fn unlisten_channel(&self, channel: &Arc<str>) {
        if !self.inner.listening.lock().remove(channel) {
            return;
        }
        let mut hub = HUB.lock().unwrap();
        if let Some(set) = hub.listeners.get_mut(channel) {
            set.remove(&self.inner.id);
            if set.is_empty() {
                hub.listeners.remove(channel);
            }
        }
    }

    pub(crate) fn drop_session(&self) {
        self.unlisten(None).ok();
        HUB.lock().unwrap().sessions.remove(&self.inner.id);
        self.clear_wire_sender();
    }
}

pub(crate) fn notify(conn: &Connection, channel: &str, payload: &str) -> Result<()> {
    let channel = validate_channel(channel)?;
    let payload = validate_payload(payload)?;
    let state = session_state(conn)?;
    let from = state.notify_session();
    deliver(&channel, &payload, from.pid());
    Ok(())
}

fn deliver(channel: &str, payload: &str, pid: i32) {
    let channel: Arc<str> = Arc::from(channel);
    let payload: Arc<str> = Arc::from(payload);
    let message = WireNotification {
        pid,
        channel: channel.clone(),
        payload,
    };
    let hub = HUB.lock().unwrap();
    let Some(listeners) = hub.listeners.get(&channel) else {
        return;
    };
    for &session_id in listeners {
        let Some(session) = hub.sessions.get(&session_id) else {
            continue;
        };
        if let Some(tx) = session.wire_tx.lock().as_ref() {
            let _ = tx.send(WireNotification {
                pid: message.pid,
                channel: message.channel.clone(),
                payload: message.payload.clone(),
            });
        }
    }
}

fn validate_channel(channel: &str) -> Result<&str> {
    if channel.is_empty() {
        return Err(sqlstate_error(
            ERRCODE_INVALID_PARAMETER_VALUE,
            "invalid channel name: empty string",
            None,
        )
        .into());
    }
    if channel.len() > CHANNEL_NAME_LIMIT {
        return Err(sqlstate_error(
            ERRCODE_INVALID_PARAMETER_VALUE,
            "channel name too long",
            None,
        )
        .into());
    }
    Ok(channel)
}

fn validate_payload(payload: &str) -> Result<&str> {
    if payload.len() > PAYLOAD_LIMIT {
        return Err(sqlstate_error(
            ERRCODE_INVALID_PARAMETER_VALUE,
            "payload string too long",
            None,
        )
        .into());
    }
    Ok(payload)
}