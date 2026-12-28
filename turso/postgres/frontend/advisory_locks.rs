//! PostgreSQL-compatible advisory locks (session scope and transaction scope).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::thread;
use std::time::Duration;

use parking_lot::Mutex;

static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);

static REGISTRY: LazyLock<Mutex<HashMap<RegistryKey, LockEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// User lock identity: one `bigint` or a `(int, int)` pair (distinct namespaces in PostgreSQL).
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(crate) enum AdvisoryLockId {
    Int8(i64),
    Int4(i32, i32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AdvisoryLockMode {
    Exclusive,
    Shared,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AdvisoryLockScope {
    Session,
    Transaction,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct RegistryKey {
    database: Arc<str>,
    id: AdvisoryLockId,
}

enum AcquireResult {
    Granted { reentrant: bool },
    Denied,
}

#[derive(Debug, Default)]
struct LockEntry {
    exclusive_owner: Option<u64>,
    exclusive_depth: u32,
    shared: HashMap<u64, u32>,
}

/// Per-connection advisory lock state (session or transaction lifetime).
#[derive(Clone, Debug)]
pub(crate) struct AdvisoryLockSession {
    owner: u64,
    database: Arc<str>,
    scope: AdvisoryLockScope,
    /// One push per successful `try_acquire` (session unlock decrements individually).
    held: Arc<Mutex<Vec<AdvisoryLockId>>>,
}

pub(crate) type AdvisoryXactSession = AdvisoryLockSession;

impl AdvisoryLockSession {
    pub(crate) fn new(database: &str, scope: AdvisoryLockScope) -> Self {
        Self {
            owner: NEXT_OWNER.fetch_add(1, Ordering::Relaxed),
            database: Arc::from(database),
            scope,
            held: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub(crate) fn try_acquire(&self, id: AdvisoryLockId, mode: AdvisoryLockMode) -> bool {
        let mut registry = REGISTRY.lock();
        let key = RegistryKey {
            database: Arc::clone(&self.database),
            id: id.clone(),
        };
        let entry = registry.entry(key).or_default();
        match self.try_acquire_on_entry(entry, mode) {
            AcquireResult::Granted { reentrant } => {
                if matches!(self.scope, AdvisoryLockScope::Session) || !reentrant {
                    self.held.lock().push(id);
                }
                true
            }
            AcquireResult::Denied => false,
        }
    }

    pub(crate) fn acquire(&self, id: AdvisoryLockId, mode: AdvisoryLockMode) {
        while !self.try_acquire(id.clone(), mode) {
            thread::sleep(Duration::from_millis(5));
        }
    }

  /// `pg_advisory_unlock` / `pg_advisory_unlock_shared`: drop one acquisition level.
    pub(crate) fn try_release(&self, id: AdvisoryLockId, mode: AdvisoryLockMode) -> bool {
        if !matches!(self.scope, AdvisoryLockScope::Session) {
            return false;
        }
        let mut registry = REGISTRY.lock();
        let key = RegistryKey {
            database: Arc::clone(&self.database),
            id: id.clone(),
        };
        let Some(entry) = registry.get_mut(&key) else {
            return false;
        };
        let released = match mode {
            AdvisoryLockMode::Exclusive => {
                if entry.exclusive_owner != Some(self.owner) {
                    false
                } else {
                    entry.exclusive_depth -= 1;
                    if entry.exclusive_depth == 0 {
                        entry.exclusive_owner = None;
                    }
                    true
                }
            }
            AdvisoryLockMode::Shared => match entry.shared.get_mut(&self.owner) {
                Some(depth) if *depth > 0 => {
                    *depth -= 1;
                    if *depth == 0 {
                        entry.shared.remove(&self.owner);
                    }
                    true
                }
                _ => false,
            },
        };
        if !released {
            return false;
        }
        self.remove_one_held(&id);
        if entry.exclusive_owner.is_none() && entry.shared.is_empty() {
            registry.remove(&key);
        }
        true
    }

    /// Transaction end (`release_advisory_xact_locks`) or `pg_advisory_unlock_all`.
    pub(crate) fn release_all(&self) {
        let mut registry = REGISTRY.lock();
        let keys: Vec<RegistryKey> = registry
            .keys()
            .filter(|key| key.database == self.database && self.owns_entry(registry.get(key)))
            .cloned()
            .collect();
        for key in keys {
            if let Some(entry) = registry.get_mut(&key) {
                if entry.exclusive_owner == Some(self.owner) {
                    entry.exclusive_owner = None;
                    entry.exclusive_depth = 0;
                }
                entry.shared.remove(&self.owner);
                if entry.exclusive_owner.is_none() && entry.shared.is_empty() {
                    registry.remove(&key);
                }
            }
        }
        self.held.lock().clear();
    }

    fn owns_entry(&self, entry: Option<&LockEntry>) -> bool {
        let Some(entry) = entry else {
            return false;
        };
        entry.exclusive_owner == Some(self.owner) || entry.shared.contains_key(&self.owner)
    }

    fn try_acquire_on_entry(
        &self,
        entry: &mut LockEntry,
        mode: AdvisoryLockMode,
    ) -> AcquireResult {
        match mode {
            AdvisoryLockMode::Exclusive => {
                if let Some(owner) = entry.exclusive_owner {
                    if owner != self.owner {
                        return AcquireResult::Denied;
                    }
                    entry.exclusive_depth += 1;
                    return AcquireResult::Granted { reentrant: true };
                }
                if entry.shared.values().any(|depth| *depth > 0) {
                    return AcquireResult::Denied;
                }
                entry.exclusive_owner = Some(self.owner);
                entry.exclusive_depth = 1;
                AcquireResult::Granted { reentrant: false }
            }
            AdvisoryLockMode::Shared => {
                if entry.exclusive_owner.is_some() {
                    return AcquireResult::Denied;
                }
                let depth = entry.shared.entry(self.owner).or_insert(0);
                let reentrant = *depth > 0;
                *depth += 1;
                AcquireResult::Granted { reentrant }
            }
        }
    }

    fn remove_one_held(&self, id: &AdvisoryLockId) {
        let mut held = self.held.lock();
        if let Some(pos) = held.iter().position(|held_id| held_id == id) {
            held.remove(pos);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Instant;

    #[test]
    fn exclusive_xact_lock_blocks_until_peer_releases() {
        let a = AdvisoryLockSession::new("lock-test-db", AdvisoryLockScope::Transaction);
        let b = Arc::new(AdvisoryLockSession::new(
            "lock-test-db",
            AdvisoryLockScope::Transaction,
        ));
        let id = AdvisoryLockId::Int8(77);
        assert!(a.try_acquire(id.clone(), AdvisoryLockMode::Exclusive));
        let waiter = Arc::clone(&b);
        let id2 = id.clone();
        let handle = thread::spawn(move || {
            waiter.acquire(id2, AdvisoryLockMode::Exclusive);
        });
        thread::sleep(Duration::from_millis(30));
        assert!(
            !handle.is_finished(),
            "second session should block on the held xact lock"
        );
        a.release_all();
        let started = Instant::now();
        handle.join().expect("waiter thread");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "waiter should unblock promptly after release"
        );
        assert!(b.try_acquire(id.clone(), AdvisoryLockMode::Exclusive));
        b.release_all();
    }

    #[test]
    fn int4_keys_are_distinct_from_int8() {
        let a = AdvisoryLockSession::new("k", AdvisoryLockScope::Transaction);
        let b = AdvisoryLockSession::new("k", AdvisoryLockScope::Transaction);
        assert!(a.try_acquire(AdvisoryLockId::Int8(1), AdvisoryLockMode::Exclusive));
        assert!(b.try_acquire(AdvisoryLockId::Int4(0, 1), AdvisoryLockMode::Exclusive));
        a.release_all();
        b.release_all();
    }

    #[test]
    fn shared_locks_allow_two_sessions() {
        let a = AdvisoryLockSession::new("s", AdvisoryLockScope::Session);
        let b = AdvisoryLockSession::new("s", AdvisoryLockScope::Session);
        let id = AdvisoryLockId::Int8(5);
        assert!(a.try_acquire(id.clone(), AdvisoryLockMode::Shared));
        assert!(b.try_acquire(id.clone(), AdvisoryLockMode::Shared));
        assert!(!b.try_acquire(id.clone(), AdvisoryLockMode::Exclusive));
        a.release_all();
        b.release_all();
    }

    #[test]
    fn session_unlock_one_level() {
        let s = AdvisoryLockSession::new("u", AdvisoryLockScope::Session);
        let id = AdvisoryLockId::Int8(9);
        assert!(s.try_acquire(id.clone(), AdvisoryLockMode::Exclusive));
        assert!(s.try_acquire(id.clone(), AdvisoryLockMode::Exclusive));
        assert!(s.try_release(id.clone(), AdvisoryLockMode::Exclusive));
        assert!(!AdvisoryLockSession::new("u", AdvisoryLockScope::Session)
            .try_acquire(id.clone(), AdvisoryLockMode::Exclusive));
        assert!(s.try_release(id, AdvisoryLockMode::Exclusive));
    }
}