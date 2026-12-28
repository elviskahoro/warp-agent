//! Cross-session row locks for `SELECT ... FOR UPDATE [SKIP LOCKED | NOWAIT]`.
//!
//! PostgreSQL holds tuple locks until transaction end. This registry is
//! process-wide, keyed by database file and table row identity, so queue
//! workers on one `tursopg` process do not double-claim rows.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};

use parking_lot::Mutex;
use turso_ast::{self as ast, RowLockClause, RowLockWaitPolicy};
use turso_core::{LimboError, Row, Value};

use crate::functions::error::ereport;
use crate::Result;
use turso_pg_catalog::errcodes;

static NEXT_LOCK_OWNER: AtomicU64 = AtomicU64::new(1);
static LOCK_REGISTRY: LazyLock<Mutex<HashMap<RowLockKey, u64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct RowLockKey {
    database: Arc<str>,
    table: Arc<str>,
    row_identity: String,
}

/// Per-connection row-lock bookkeeping.
#[derive(Clone, Debug)]
pub(crate) struct RowLockSession {
    owner: u64,
    database: Arc<str>,
    held: Arc<Mutex<Vec<RowLockKey>>>,
}

impl RowLockSession {
    pub(crate) fn new(database: &str) -> Self {
        Self {
            owner: NEXT_LOCK_OWNER.fetch_add(1, Ordering::Relaxed),
            database: Arc::from(database),
            held: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub(crate) fn release_all(&self) {
        let keys = std::mem::take(&mut *self.held.lock());
        if keys.is_empty() {
            return;
        }
        let mut registry = LOCK_REGISTRY.lock();
        for key in keys {
            if registry.get(&key) == Some(&self.owner) {
                registry.remove(&key);
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct RowLockPlan {
    pub clause: RowLockClause,
    pub table: Arc<str>,
}

impl RowLockSession {
    /// Returns `true` when the row should be delivered to the client.
    pub(crate) fn claim_row(&self, plan: &RowLockPlan, row: &Row) -> Result<bool> {
        let row_identity = row_identity_from_values(row);
        let key = RowLockKey {
            database: Arc::clone(&self.database),
            table: Arc::clone(&plan.table),
            row_identity,
        };
        let mut registry = LOCK_REGISTRY.lock();
        if let Some(&owner) = registry.get(&key) {
            if owner != self.owner {
                return Ok(match plan.clause.wait_policy {
                    RowLockWaitPolicy::SkipLocked => false,
                    RowLockWaitPolicy::NoWait => {
                        return Err(LimboError::from(ereport(
                            errcodes::ERRCODE_LOCK_NOT_AVAILABLE,
                            "could not obtain lock on row in relation",
                        ))
                        .into());
                    }
                    RowLockWaitPolicy::Wait => {
                        return Err(
                            LimboError::from(crate::functions::error::Report::unsupported(
                                "blocking FOR UPDATE is not supported yet",
                            ))
                            .into(),
                        );
                    }
                });
            }
        } else {
            registry.insert(key.clone(), self.owner);
            self.held.lock().push(key);
        }
        Ok(true)
    }
}

fn row_identity_from_values(row: &Row) -> String {
    row.get_values()
        .map(|value| value_to_lock_part(value))
        .collect::<Vec<_>>()
        .join("\x1f")
}

fn value_to_lock_part(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        other => other.to_string(),
    }
}

pub(crate) fn row_lock_plan_from_select(
    select: &turso_ast::Select,
) -> Option<RowLockPlan> {
    let clause = select.row_lock?;
    let table = primary_from_table(select)?;
    Some(RowLockPlan {
        clause,
        table: Arc::from(table),
    })
}

fn primary_from_table(select: &turso_ast::Select) -> Option<&str> {
    let turso_ast::OneSelect::Select { from, .. } = &select.body.select else {
        return None;
    };
    let from = from.as_ref()?;
    match from.select.as_ref() {
        turso_ast::SelectTable::Table(name, _, _) => Some(name.name.as_str()),
        _ => None,
    }
}

pub(crate) fn row_lock_plan_from_stmt(stmt: &turso_ast::Stmt) -> Option<RowLockPlan> {
    match stmt {
        turso_ast::Stmt::Select(select) => row_lock_plan_from_select(select),
        _ => None,
    }
}

/// `SKIP LOCKED` must skip before `LIMIT` is applied. When the limit is a
/// literal, run without SQL `LIMIT` and cap rows in the frontend instead.
pub(crate) fn peel_skip_locked_limit(cmd: &mut turso_ast::Cmd) -> Option<usize> {
    let turso_ast::Cmd::Stmt(turso_ast::Stmt::Select(select)) = cmd else {
        return None;
    };
    let plan = row_lock_plan_from_select(select)?;
    if plan.clause.wait_policy != RowLockWaitPolicy::SkipLocked {
        return None;
    }
    let limit = select.limit.take()?;
    limit_as_usize(&limit)
}

fn limit_as_usize(limit: &turso_ast::Limit) -> Option<usize> {
    let ast::Expr::Literal(ast::Literal::Numeric(count)) = limit.expr.as_ref() else {
        return None;
    };
    count.parse().ok().filter(|n| *n > 0)
}