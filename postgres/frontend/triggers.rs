//! `CREATE TRIGGER` and firing AFTER INSERT row triggers for DBOS NOTIFY paths.

use std::sync::Arc;

use turso_ast as ast;
use turso_core::{Connection, LimboError, Row, Value};
use turso_pg_parser::translator::{PgCreateTriggerStmt, PgDropTriggerStmt};

use crate::catalog;
use crate::error::{not_supported, sqlstate_error};
use crate::schema_state::schema_state;
use crate::session::session_state;
use crate::sql_functions::{self, search_namespaces};
use crate::trigger_catalog::{
    emit_create_trigger, emit_drop_trigger, encode_tgtype, undefined_table, undefined_trigger,
    RowTrigger,
};
use turso_pg_catalog::errcodes::ERRCODE_UNDEFINED_FUNCTION;

#[derive(Clone, Debug)]
pub(crate) struct InsertTriggerPlan {
    pub table_oid: i64,
    pub function_oids: Arc<[i64]>,
    pub column_names: Arc<[String]>,
    /// Hidden `RETURNING` rows are for trigger firing only.
    pub suppress_client_rows: bool,
}

pub(crate) fn drop_statement(
    conn: &Arc<Connection>,
    stmt: &PgDropTriggerStmt,
) -> turso_core::Result<Option<turso_core::ast::Stmt>> {
    let schema = conn.current_schema();
    let state = schema_state(&schema).ok_or_else(|| {
        LimboError::InternalError("schema state is not loaded".to_string())
    })?;
    let namespace = sql_functions::creation_namespace(
        conn,
        stmt.table_schema.as_deref(),
        "a trigger",
    )?
    .1;
    let table_oid = catalog::stored_relation_oid(&schema, namespace, &stmt.table_name)
        .ok_or_else(|| undefined_table(&stmt.table_name))?;
    let trigger = state
        .triggers
        .get_on_table(table_oid, &stmt.name)
        .or_else(|| state.triggers.find_by_name(&stmt.name));
    match trigger {
        Some(trigger) => {
            session_state(conn)?.keep_dropped_trigger_oid(&stmt.sql, trigger.oid);
            Ok(Some(turso_core::ast::Stmt::DialectCatalog {
                sql: stmt.sql.clone(),
            }))
        }
        None if stmt.if_exists => Ok(None),
        None => Err(undefined_trigger(&stmt.name).into()),
    }
}

pub(crate) fn create_statement(
    conn: &Arc<Connection>,
    stmt: &PgCreateTriggerStmt,
) -> turso_core::Result<turso_core::ast::Stmt> {
    let (trigger, sql) = create_trigger_for_emit(conn, stmt)?;
    session_state(conn)?.keep_created_trigger(&sql, trigger);
    Ok(turso_core::ast::Stmt::DialectCatalog { sql })
}

/// Checked `CREATE TRIGGER` that returns the row to store.
pub(crate) fn create_trigger_for_emit(
    conn: &Arc<Connection>,
    stmt: &PgCreateTriggerStmt,
) -> turso_core::Result<(RowTrigger, String)> {
    check_supported(stmt)?;
    if stmt.when_clause {
        return Err(not_supported("WHEN on CREATE TRIGGER"));
    }
    if !stmt.columns.is_empty() {
        return Err(not_supported("UPDATE OF column list on CREATE TRIGGER"));
    }
    let schema = conn.current_schema();
    let namespace = sql_functions::creation_namespace(
        conn,
        stmt.table_schema.as_deref(),
        "a trigger",
    )?
    .1;
    let table_oid = catalog::stored_relation_oid(&schema, namespace, &stmt.table_name)
        .ok_or_else(|| undefined_table(&stmt.table_name))?;
    let function_oid =
        resolve_trigger_function(conn, &schema, &stmt.function_schema, &stmt.function_name)?;
    let tgtype = encode_tgtype(stmt.for_each_row, stmt.timing, stmt.events);
    Ok((
        RowTrigger {
            oid: 0,
            name: stmt.name.clone(),
            table_oid,
            function_oid,
            tgtype,
        },
        stmt.sql.clone(),
    ))
}

fn check_supported(stmt: &PgCreateTriggerStmt) -> turso_core::Result<()> {
    if stmt.is_constraint {
        return Err(not_supported("CONSTRAINT TRIGGER"));
    }
    if !stmt.for_each_row {
        return Err(not_supported("FOR EACH STATEMENT triggers"));
    }
    if stmt.timing != 0 {
        return Err(not_supported("BEFORE or INSTEAD OF triggers"));
    }
    if stmt.events & 4 == 0 || stmt.events & (4 | 8 | 16 | 32) != 4 {
        return Err(not_supported(
            "trigger events other than AFTER INSERT FOR EACH ROW",
        ));
    }
    Ok(())
}

fn resolve_trigger_function(
    conn: &Connection,
    schema: &turso_core::schema::Schema,
    function_schema: &Option<String>,
    function_name: &str,
) -> turso_core::Result<i64> {
    let state = schema_state(schema).ok_or_else(|| {
        LimboError::InternalError("schema state is not loaded".to_string())
    })?;
    let namespaces = if let Some(name) = function_schema {
        vec![sql_functions::creation_namespace(conn, Some(name.as_str()), "a function")?.1]
    } else {
        search_namespaces(conn.search_order_with_catalog())
    };
    for namespace in namespaces {
        if let Some(function) = state.functions.get(namespace, function_name, 0) {
            return Ok(function.oid);
        }
    }
    Err(sqlstate_error(
        ERRCODE_UNDEFINED_FUNCTION,
        format!("function {}() does not exist", function_name),
        None,
    )
    .into())
}

pub(crate) fn try_emit_create(
    program: &mut turso_core::ProgramBuilder,
    ctx: &turso_core::CmdContext<'_>,
    sql: &str,
) -> turso_core::Result<bool> {
    let Some(trigger) = session_state(ctx.connection)?.take_created_trigger(sql) else {
        return Ok(false);
    };
    emit_create_trigger(program, ctx, &trigger, sql)?;
    Ok(true)
}

pub(crate) fn try_emit_drop(
    program: &mut turso_core::ProgramBuilder,
    ctx: &turso_core::CmdContext<'_>,
    sql: &str,
) -> turso_core::Result<bool> {
    let Some(oid) = session_state(ctx.connection)?.take_dropped_trigger_oid(sql) else {
        return Ok(false);
    };
    emit_drop_trigger(program, ctx, oid)?;
    Ok(true)
}

pub(crate) fn peel_insert_for_triggers(
    conn: &Arc<Connection>,
    cmd: &mut ast::Cmd,
) -> Option<InsertTriggerPlan> {
    let ast::Cmd::Stmt(ast::Stmt::Insert {
        tbl_name,
        returning,
        ..
    }) = cmd
    else {
        return None;
    };
    let schema = conn.current_schema();
    let default_schema;
    let schema_name = match &tbl_name.namespace {
        Some(ns) => Some(ns.as_str()),
        None => {
            default_schema = crate::session::current_schema(conn);
            default_schema.as_deref()
        }
    };
    let namespace = crate::session::relation_lookup_namespaces(conn, schema_name)
        .into_iter()
        .next()?;
    let namespace_id = namespace.target.id;
    let table_name = tbl_name.name.as_str();
    let table_oid = catalog::stored_relation_oid(&schema, namespace_id, table_name)?;
    let state = schema_state(&schema)?;
    let triggers: Vec<_> = state.triggers.after_insert_row(table_oid).collect();
    if triggers.is_empty() {
        return None;
    }
    let btree = schema.get_btree_table(namespace_id, table_name)?;
    let column_names: Arc<[String]> = btree
        .columns()
        .iter()
        .map(|c| c.name.clone())
        .collect();
    let suppress_client_rows = returning.is_empty();
    if suppress_client_rows {
        let ast::Cmd::Stmt(ast::Stmt::Insert { returning, .. }) = cmd else {
            unreachable!();
        };
        *returning = column_names
            .iter()
            .map(|name| {
                ast::ResultColumn::Expr(
                    Box::new(ast::Expr::Id(ast::Name::exact(name.clone()))),
                    None,
                )
            })
            .collect();
    }
    Some(InsertTriggerPlan {
        table_oid,
        function_oids: triggers.iter().map(|t| t.function_oid).collect(),
        column_names,
        suppress_client_rows,
    })
}

pub(crate) fn fire_after_insert_row(
    conn: &Arc<Connection>,
    plan: &InsertTriggerPlan,
    row: &Row,
) -> turso_core::Result<()> {
    let values: Vec<Value> = row.get_values().cloned().collect();
    if values.len() != plan.column_names.len() {
        return Err(LimboError::InternalError(format!(
            "INSERT RETURNING column count {} != table column count {}",
            values.len(),
            plan.column_names.len()
        )));
    }
    let mut by_name = std::collections::HashMap::new();
    for (name, value) in plan.column_names.iter().zip(values) {
        by_name.insert(name.clone(), value);
    }
    for &function_oid in plan.function_oids.iter() {
        let oid = u32::try_from(function_oid).map_err(|_| {
            LimboError::InternalError(format!("trigger function oid {function_oid} out of range"))
        })?;
        crate::plpgsql::call_trigger_function(conn, oid, &by_name)?;
    }
    Ok(())
}
