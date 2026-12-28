//! Transaction-scoped advisory locks (`pg_try_advisory_xact_lock`), process-wide per database file.
//!
//! DBOS uses these to serialize queue claims against shared concurrency budgets. Locks are held
//! until the owning connection's transaction ends, matching PostgreSQL's xact-scoped advisory locks.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};

use parking_lot::Mutex;

static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);
static XACT_REGISTRY: LazyLock<Mutex<HashMap<XactLockKey, u64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct XactLockKey {
    database: Arc<str>,
    key: i64,
}

/// Per-connection bookkeeping for transaction advisory locks.
#[derive(Clone, Debug)]
pub(crate) struct AdvisoryXactSession {
    owner: u64,
    database: Arc<str>,
    held: Arc<Mutex<Vec<i64>>>,
}

impl AdvisoryXactSession {
    pub(crate) fn new(database: &str) -> Self {
        Self {
            owner: NEXT_OWNER.fetch_add(1, Ordering::Relaxed),
            database: Arc::from(database),
            held: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// PostgreSQL `pg_try_advisory_xact_lock`: non-blocking; same session may take the same key twice.
    pub(crate) fn try_lock(&self, key: i64) -> bool {
        let registry_key = XactLockKey {
            database: Arc::clone(&self.database),
            key,
        };
        let mut registry = XACT_REGISTRY.lock();
        if let Some(&owner) = registry.get(&registry_key) {
            return owner == self.owner;
        }
        registry.insert(registry_key, self.owner);
        self.held.lock().push(key);
        true
    }

    pub(crate) fn release_all(&self) {
        let keys = std::mem::take(&mut *self.held.lock());
        if keys.is_empty() {
            return;
        }
        let mut registry = XACT_REGISTRY.lock();
        for key in keys {
            let registry_key = XactLockKey {
                database: Arc::clone(&self.database),
                key,
            };
            if registry.get(&registry_key) == Some(&self.owner) {
                registry.remove(&registry_key);
            }
        }
    }
}