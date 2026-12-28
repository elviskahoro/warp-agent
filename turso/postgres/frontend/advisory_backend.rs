//! `pg_advisory_*` and `pg_*_advisory_*_lock*` backend ports.

use crate::advisory_locks::{AdvisoryLockId, AdvisoryLockMode, AdvisoryLockSession};
use crate::functions::datum;
use crate::functions::error::{ereport, ERRCODE_NULL_VALUE_NOT_ALLOWED};
use crate::functions::{Port, PortFn};
use turso_core::types::Value;
use turso_core::{Connection, Register, Result};

pub(crate) const PORTS: &[Port] = &[
    Port::new("pg_advisory_lock_int8", PortFn::Backend(pg_advisory_lock_int8)),
    Port::new(
        "pg_advisory_lock_shared_int8",
        PortFn::Backend(pg_advisory_lock_shared_int8),
    ),
    Port::new(
        "pg_try_advisory_lock_int8",
        PortFn::Backend(pg_try_advisory_lock_int8),
    ),
    Port::new(
        "pg_try_advisory_lock_shared_int8",
        PortFn::Backend(pg_try_advisory_lock_shared_int8),
    ),
    Port::new(
        "pg_advisory_unlock_int8",
        PortFn::Backend(pg_advisory_unlock_int8),
    ),
    Port::new(
        "pg_advisory_unlock_shared_int8",
        PortFn::Backend(pg_advisory_unlock_shared_int8),
    ),
    Port::new("pg_advisory_lock_int4", PortFn::Backend(pg_advisory_lock_int4)),
    Port::new(
        "pg_advisory_lock_shared_int4",
        PortFn::Backend(pg_advisory_lock_shared_int4),
    ),
    Port::new(
        "pg_try_advisory_lock_int4",
        PortFn::Backend(pg_try_advisory_lock_int4),
    ),
    Port::new(
        "pg_try_advisory_lock_shared_int4",
        PortFn::Backend(pg_try_advisory_lock_shared_int4),
    ),
    Port::new(
        "pg_advisory_unlock_int4",
        PortFn::Backend(pg_advisory_unlock_int4),
    ),
    Port::new(
        "pg_advisory_unlock_shared_int4",
        PortFn::Backend(pg_advisory_unlock_shared_int4),
    ),
    Port::new("pg_advisory_unlock_all", PortFn::Backend(pg_advisory_unlock_all)),
    Port::new(
        "pg_advisory_xact_lock_int8",
        PortFn::Backend(pg_advisory_xact_lock_int8),
    ),
    Port::new(
        "pg_advisory_xact_lock_shared_int8",
        PortFn::Backend(pg_advisory_xact_lock_shared_int8),
    ),
    Port::new(
        "pg_try_advisory_xact_lock_int8",
        PortFn::Backend(pg_try_advisory_xact_lock_int8),
    ),
    Port::new(
        "pg_try_advisory_xact_lock_shared_int8",
        PortFn::Backend(pg_try_advisory_xact_lock_shared_int8),
    ),
    Port::new(
        "pg_advisory_xact_lock_int4",
        PortFn::Backend(pg_advisory_xact_lock_int4),
    ),
    Port::new(
        "pg_advisory_xact_lock_shared_int4",
        PortFn::Backend(pg_advisory_xact_lock_shared_int4),
    ),
    Port::new(
        "pg_try_advisory_xact_lock_int4",
        PortFn::Backend(pg_try_advisory_xact_lock_int4),
    ),
    Port::new(
        "pg_try_advisory_xact_lock_shared_int4",
        PortFn::Backend(pg_try_advisory_xact_lock_shared_int4),
    ),
];

fn session_locks(conn: &Connection) -> Result<std::sync::Arc<AdvisoryLockSession>> {
    let state = crate::session::session_state(conn)?;
    Ok(state.advisory_session(conn))
}

fn xact_locks(conn: &Connection) -> Result<std::sync::Arc<AdvisoryLockSession>> {
    let state = crate::session::session_state(conn)?;
    Ok(state.advisory_xact_session(conn))
}

fn int8_key(args: &[Register]) -> Result<i64> {
    match args[0].get_value() {
        Value::Null => Err(ereport(
            ERRCODE_NULL_VALUE_NOT_ALLOWED,
            "advisory lock key cannot be NULL",
        )),
        value => Ok(datum::get_int64(value)),
    }
}

fn int4_key(args: &[Register]) -> Result<AdvisoryLockId> {
    let class = int4_arg(args, 0)?;
    let obj = int4_arg(args, 1)?;
    Ok(AdvisoryLockId::Int4(class, obj))
}

fn int4_arg(args: &[Register], index: usize) -> Result<i32> {
    match args[index].get_value() {
        Value::Null => Err(ereport(
            ERRCODE_NULL_VALUE_NOT_ALLOWED,
            "advisory lock key cannot be NULL",
        )),
        value => Ok(datum::get_int32(value)),
    }
}

fn pg_advisory_lock_int8(conn: &Connection, args: &[Register]) -> Result<Value> {
    session_locks(conn)?.acquire(AdvisoryLockId::Int8(int8_key(args)?), AdvisoryLockMode::Exclusive);
    Ok(Value::Null)
}

fn pg_advisory_lock_shared_int8(conn: &Connection, args: &[Register]) -> Result<Value> {
    session_locks(conn)?.acquire(AdvisoryLockId::Int8(int8_key(args)?), AdvisoryLockMode::Shared);
    Ok(Value::Null)
}

fn pg_try_advisory_lock_int8(conn: &Connection, args: &[Register]) -> Result<Value> {
    let ok = session_locks(conn)?
        .try_acquire(AdvisoryLockId::Int8(int8_key(args)?), AdvisoryLockMode::Exclusive);
    Ok(Value::from_i64(i64::from(ok)))
}

fn pg_try_advisory_lock_shared_int8(conn: &Connection, args: &[Register]) -> Result<Value> {
    let ok = session_locks(conn)?
        .try_acquire(AdvisoryLockId::Int8(int8_key(args)?), AdvisoryLockMode::Shared);
    Ok(Value::from_i64(i64::from(ok)))
}

fn pg_advisory_unlock_int8(conn: &Connection, args: &[Register]) -> Result<Value> {
    let ok = session_locks(conn)?
        .try_release(AdvisoryLockId::Int8(int8_key(args)?), AdvisoryLockMode::Exclusive);
    Ok(Value::from_i64(i64::from(ok)))
}

fn pg_advisory_unlock_shared_int8(conn: &Connection, args: &[Register]) -> Result<Value> {
    let ok = session_locks(conn)?
        .try_release(AdvisoryLockId::Int8(int8_key(args)?), AdvisoryLockMode::Shared);
    Ok(Value::from_i64(i64::from(ok)))
}

fn pg_advisory_lock_int4(conn: &Connection, args: &[Register]) -> Result<Value> {
    session_locks(conn)?.acquire(int4_key(args)?, AdvisoryLockMode::Exclusive);
    Ok(Value::Null)
}

fn pg_advisory_lock_shared_int4(conn: &Connection, args: &[Register]) -> Result<Value> {
    session_locks(conn)?.acquire(int4_key(args)?, AdvisoryLockMode::Shared);
    Ok(Value::Null)
}

fn pg_try_advisory_lock_int4(conn: &Connection, args: &[Register]) -> Result<Value> {
    let ok = session_locks(conn)?.try_acquire(int4_key(args)?, AdvisoryLockMode::Exclusive);
    Ok(Value::from_i64(i64::from(ok)))
}

fn pg_try_advisory_lock_shared_int4(conn: &Connection, args: &[Register]) -> Result<Value> {
    let ok = session_locks(conn)?.try_acquire(int4_key(args)?, AdvisoryLockMode::Shared);
    Ok(Value::from_i64(i64::from(ok)))
}

fn pg_advisory_unlock_int4(conn: &Connection, args: &[Register]) -> Result<Value> {
    let ok = session_locks(conn)?.try_release(int4_key(args)?, AdvisoryLockMode::Exclusive);
    Ok(Value::from_i64(i64::from(ok)))
}

fn pg_advisory_unlock_shared_int4(conn: &Connection, args: &[Register]) -> Result<Value> {
    let ok = session_locks(conn)?.try_release(int4_key(args)?, AdvisoryLockMode::Shared);
    Ok(Value::from_i64(i64::from(ok)))
}

fn pg_advisory_unlock_all(conn: &Connection, _args: &[Register]) -> Result<Value> {
    session_locks(conn)?.release_all();
    Ok(Value::Null)
}

fn pg_advisory_xact_lock_int8(conn: &Connection, args: &[Register]) -> Result<Value> {
    xact_locks(conn)?.acquire(AdvisoryLockId::Int8(int8_key(args)?), AdvisoryLockMode::Exclusive);
    Ok(Value::Null)
}

fn pg_advisory_xact_lock_shared_int8(conn: &Connection, args: &[Register]) -> Result<Value> {
    xact_locks(conn)?.acquire(AdvisoryLockId::Int8(int8_key(args)?), AdvisoryLockMode::Shared);
    Ok(Value::Null)
}

fn pg_try_advisory_xact_lock_int8(conn: &Connection, args: &[Register]) -> Result<Value> {
    let ok = xact_locks(conn)?
        .try_acquire(AdvisoryLockId::Int8(int8_key(args)?), AdvisoryLockMode::Exclusive);
    Ok(Value::from_i64(i64::from(ok)))
}

fn pg_try_advisory_xact_lock_shared_int8(conn: &Connection, args: &[Register]) -> Result<Value> {
    let ok = xact_locks(conn)?
        .try_acquire(AdvisoryLockId::Int8(int8_key(args)?), AdvisoryLockMode::Shared);
    Ok(Value::from_i64(i64::from(ok)))
}

fn pg_advisory_xact_lock_int4(conn: &Connection, args: &[Register]) -> Result<Value> {
    xact_locks(conn)?.acquire(int4_key(args)?, AdvisoryLockMode::Exclusive);
    Ok(Value::Null)
}

fn pg_advisory_xact_lock_shared_int4(conn: &Connection, args: &[Register]) -> Result<Value> {
    xact_locks(conn)?.acquire(int4_key(args)?, AdvisoryLockMode::Shared);
    Ok(Value::Null)
}

fn pg_try_advisory_xact_lock_int4(conn: &Connection, args: &[Register]) -> Result<Value> {
    let ok = xact_locks(conn)?.try_acquire(int4_key(args)?, AdvisoryLockMode::Exclusive);
    Ok(Value::from_i64(i64::from(ok)))
}

fn pg_try_advisory_xact_lock_shared_int4(conn: &Connection, args: &[Register]) -> Result<Value> {
    let ok = xact_locks(conn)?.try_acquire(int4_key(args)?, AdvisoryLockMode::Shared);
    Ok(Value::from_i64(i64::from(ok)))
}