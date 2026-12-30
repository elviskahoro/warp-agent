//! Agent run dispatch: shared Dagger flow via local (DBOS) or RWX wrapper.

mod rwx;

pub use rwx::RwxDispatcher;

use crate::runs::RunStore;

pub trait Dispatcher: Send + Sync {
    fn dispatch(
        &mut self,
        run_id: &str,
        prompt: &str,
        title: &str,
        repo: &str,
        checkout: &str,
    ) -> bool;
    fn cancel(&mut self, external_id: &str);
    fn reap(&mut self, store: &mut RunStore);
}

pub struct RecordingDispatcher {
    pub dispatched: Vec<String>,
    pub cancelled: Vec<String>,
    pub ok: bool,
}

impl RecordingDispatcher {
    pub fn new(ok: bool) -> Self {
        Self {
            dispatched: Vec::new(),
            cancelled: Vec::new(),
            ok,
        }
    }
}

impl Dispatcher for RecordingDispatcher {
    fn dispatch(
        &mut self,
        run_id: &str,
        _prompt: &str,
        _title: &str,
        _repo: &str,
        _checkout: &str,
    ) -> bool {
        self.dispatched.push(run_id.to_string());
        self.ok
    }

    fn cancel(&mut self, external_id: &str) {
        self.cancelled.push(external_id.to_string());
    }

    fn reap(&mut self, _store: &mut RunStore) {}
}

/// `rwx` / `cloud` when configured; otherwise [`RecordingDispatcher`] (no-op) unless the binary
/// supplies a local dispatcher (`warp-server` sets `WARP_DISPATCH_MODE=embedded`).
pub fn dispatcher_from_env() -> Box<dyn Dispatcher + Send> {
    match std::env::var("WARP_DISPATCH_MODE")
        .unwrap_or_default()
        .to_lowercase()
        .as_str()
    {
        "rwx" | "cloud" => Box::new(RwxDispatcher::from_env()),
        _ if !std::env::var("WARP_RWX_REPO").unwrap_or_default().is_empty() => {
            Box::new(RwxDispatcher::from_env())
        }
        _ => Box::new(RecordingDispatcher::new(true)),
    }
}