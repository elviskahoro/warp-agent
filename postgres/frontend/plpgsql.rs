//! PL/pgSQL functions, interpreted at call time.
//!
//! A PL/pgSQL function is never inlined: the typer resolves the call to
//! [`PlpgsqlFunc`], and the interpreter runs the body statement by statement
//! through the frontend (SPI in PostgreSQL terms), with the function's
//! parameters and declared variables substituted as bound parameters.
//!
//! The interpreter covers the subset of PL/pgSQL that real bodies use:
//! DECLARE with defaults, assignment, IF/ELSIF/ELSE, RAISE EXCEPTION with
//! USING DETAIL/ERRCODE, PERFORM, RETURN, nested blocks with EXCEPTION
//! WHEN handlers, and SQL statements (INSERT/UPDATE/DELETE/SELECT) whose
//! expressions are evaluated by the SQL engine itself. Anything outside that
//! subset is refused with 0A000 naming the construct, as elsewhere in the
//! frontend. Loops, cursors and SELECT ... INTO follow when a body needs
//! them.

use std::collections::HashMap;
use std::sync::Arc;

use turso_core::dialect::{CallContext, DialectScalarFunc};
use turso_core::{Connection, Register, Value};

use crate::typing::Oid;

/// A call of a user PL/pgSQL function, by the oid `pg_proc` gives it.
#[derive(Debug)]
pub(crate) struct PlpgsqlFunc {
    oid: Oid,
}

impl PlpgsqlFunc {
    pub(crate) fn new(oid: Oid) -> Self {
        Self { oid }
    }
}

impl DialectScalarFunc for PlpgsqlFunc {
    fn call(&self, context: &CallContext<'_>, args: &[Register]) -> turso_core::Result<Value> {
        interpreter::call(self.oid, context.connection, args)
    }
}

pub(crate) fn call_trigger_function(
    connection: &Arc<Connection>,
    oid: Oid,
    new_row: &HashMap<String, Value>,
) -> turso_core::Result<()> {
    interpreter::call_trigger(oid, connection, new_row)
}

mod interpreter {
    use super::*;
    use crate::environment::unsupported;
    use std::collections::HashMap;
    use turso_core::{LimboError, MAIN_DB_ID};
    use turso_pg_parser::pg_query::protobuf as pg;
    use turso_pg_parser::translator::PostgreSQLTranslator;

    /// One datum (parameter or DECLARE variable) of the parsed body, by
    /// datum number: `datums[dno]` is the variable PL/pgSQL statements name
    /// by that number.
    #[derive(Clone)]
    struct DatumInfo {
        name: String,
        /// The DECLARE default expression text, when the datum has one.
        default_query: Option<String>,
        /// The datum's type as a cast target (`text`, `json[]`), so a
        /// substituted parameter has a determined type at SQL compile time.
        type_name: Option<String>,
        is_recfield: bool,
    }

    /// The interpreter's variables, by datum number.
    struct Frame {
        datums: Vec<DatumInfo>,
        slots: Vec<Value>,
        /// Variable name (as the parser folded it) to datum number.
        names: HashMap<String, usize>,
        /// `(record name, field name)` → datum slot for a `RECfield`.
        rec_fields: HashMap<(String, String), usize>,
    }

    /// How a block or statement finished.
    enum Flow {
        Normal,
        Return(Value),
    }

    pub(super) fn call(
        oid: Oid,
        connection: &Arc<Connection>,
        args: &[Register],
    ) -> turso_core::Result<Value> {
        let (source, param_names, arg_types, return_type_name, defaults) =
            definition_parts(connection, oid)?;
        let parsed = parse_body(&source, &param_names, &arg_types, &return_type_name)?;
        let mut frame = Frame {
            datums: parsed.datums,
            slots: Vec::new(),
            names: HashMap::new(),
            rec_fields: parsed.rec_fields,
        };
        frame.slots.resize(frame.datums.len(), Value::Null);
        for (dno, datum) in frame.datums.iter().enumerate() {
            frame.names.insert(datum.name.clone(), dno);
            frame.names.insert(datum.name.to_ascii_lowercase(), dno);
        }
        // Parameters occupy the first datum slots, in declaration order.
        for (index, arg) in args.iter().enumerate() {
            if index < frame.slots.len() {
                frame.slots[index] = arg.get_value().clone();
            }
        }
        let mut interp = Interp {
            connection,
            frame: &mut frame,
            pending_params: Vec::new(),
        };
        // Parameters the call omitted take their DEFAULT expression.
        for (index, default) in defaults.iter().enumerate().skip(args.len()) {
            if let Some(default_sql) = default {
                let value = interp.eval_expr_text(default_sql)?;
                interp.frame.slots[index] = value;
            }
        }
        match interp.exec_block(&parsed.action)? {
            Flow::Normal => Ok(Value::Null),
            Flow::Return(value) => Ok(value),
        }
    }

    /// The stored pieces of a PL/pgSQL function definition: body, parameter
    /// names, parameter type names for a synthetic CREATE FUNCTION, return
    /// type name, and each parameter's DEFAULT expression text.
    type DefinitionParts = (
        String,
        Vec<Option<String>>,
        Vec<String>,
        String,
        Vec<Option<String>>,
    );

    /// The stored definition of the PL/pgSQL function `oid`.
    fn definition_parts(
        connection: &Arc<Connection>,
        oid: Oid,
    ) -> turso_core::Result<DefinitionParts> {
        let parts = connection.with_schema(MAIN_DB_ID, |schema| {
            let state = crate::schema_state::schema_state(schema)
                .ok_or_else(|| LimboError::InternalError("no schema state".to_string()))?;
            let function = state
                .typer()
                .catalog()
                .sql_function(oid)
                .ok_or_else(|| LimboError::InternalError("no such SQL function".to_string()))?;
            let definition = &function.definition;
            let source = definition
                .plpgsql_source()
                .ok_or_else(|| unsupported("a non-PL/pgSQL function"))?
                .to_string();
            let mut arg_types = Vec::new();
            for arg_oid in &definition.argument_types {
                arg_types.push(crate::sql_functions::type_name(
                    connection, schema, *arg_oid,
                )?);
            }
            let return_type_name =
                crate::sql_functions::type_name(connection, schema, definition.return_type)?;
            let param_names: Vec<Option<String>> = definition
                .parameters
                .iter()
                .map(|parameter| parameter.name.clone())
                .collect();
            let defaults: Vec<Option<String>> = definition
                .parameters
                .iter()
                .map(|parameter| parameter.default.as_ref().map(|expr| expr.to_string()))
                .collect();
            Ok((source, param_names, arg_types, return_type_name, defaults))
        });
        parts
    }

    /// A parsed PL/pgSQL body: every datum in datum-number order, and the
    /// outermost block.
    struct ParsedBody {
        datums: Vec<DatumInfo>,
        rec_fields: HashMap<(String, String), usize>,
        action: pg::PLpgSqlStmtBlock,
    }

    pub(super) fn call_trigger(
        oid: Oid,
        connection: &Arc<Connection>,
        new_row: &HashMap<String, Value>,
    ) -> turso_core::Result<()> {
        let (source, param_names, arg_types, return_type_name, _defaults) =
            definition_parts(connection, oid)?;
        let parsed = parse_body(&source, &param_names, &arg_types, &return_type_name)?;
        let rec_fields = parsed.rec_fields.clone();
        let datums = parsed.datums;
        let slot_count = datums.len();
        let mut frame = Frame {
            datums,
            slots: vec![Value::Null; slot_count],
            names: HashMap::new(),
            rec_fields,
        };
        for (index, datum) in frame.datums.iter().enumerate() {
            frame.names.insert(datum.name.clone(), index);
            frame
                .names
                .insert(datum.name.to_ascii_lowercase(), index);
        }
        for ((rec, field), slot) in &parsed.rec_fields {
            if rec.eq_ignore_ascii_case("new") {
                if let Some(value) = new_row.get(field).or_else(|| {
                    new_row
                        .iter()
                        .find(|(name, _)| name.eq_ignore_ascii_case(field))
                        .map(|(_, v)| v)
                }) {
                    if *slot < frame.slots.len() {
                        frame.slots[*slot] = value.clone();
                    }
                }
            }
        }
        let mut interp = Interp {
            connection,
            frame: &mut frame,
            pending_params: Vec::new(),
        };
        let _ = interp.exec_block(&parsed.action)?;
        Ok(())
    }

    /// Parses `source` with libpg_query's PL/pgSQL parser, behind a
    /// synthetic CREATE FUNCTION carrying the function's own signature.
    fn parse_body(
        source: &str,
        param_names: &[Option<String>],
        arg_types: &[String],
        return_type_name: &str,
    ) -> turso_core::Result<ParsedBody> {
        let mut args_sql = String::new();
        for (index, (name, ty)) in param_names.iter().zip(arg_types).enumerate() {
            if index > 0 {
                args_sql.push_str(", ");
            }
            match name {
                Some(name) => args_sql.push_str(&format!("{name} {ty}")),
                None => args_sql.push_str(ty),
            }
        }
        let sql = format!(
            "CREATE FUNCTION turso_plpgsql_interp({args_sql}) RETURNS {return_type_name} \
             LANGUAGE plpgsql AS $turso_interp${source}$turso_interp$"
        );
        let result = turso_pg_parser::pg_query::parse_plpgsql_protobuf(&sql)
            .map_err(|error| unsupported(format!("parse of the PL/pgSQL body: {error}")))?;
        let function = result
            .functions
            .into_iter()
            .next()
            .and_then(|raw| raw.function)
            .ok_or_else(|| unsupported("parse of the PL/pgSQL body: no function"))?;
        fn datum_dno(datum: &pg::PLpgSqlDatum) -> turso_core::Result<i32> {
            Ok(match &datum.node {
                Some(pg::p_lpg_sql_datum::Node::Var(var)) => var.dno,
                Some(pg::p_lpg_sql_datum::Node::Rec(rec)) => rec.dno,
                Some(pg::p_lpg_sql_datum::Node::Recfield(field)) => field.dno,
                Some(pg::p_lpg_sql_datum::Node::Row(_)) => {
                    return Err(unsupported("a PL/pgSQL ROW variable"));
                }
                None => return Err(unsupported("an empty PL/pgSQL datum")),
            })
        }
        let max_dno = function
            .datums
            .iter()
            .map(datum_dno)
            .collect::<turso_core::Result<Vec<_>>>()?
            .into_iter()
            .max()
            .unwrap_or(0);
        let mut datums = vec![
            DatumInfo {
                name: String::new(),
                default_query: None,
                type_name: None,
                is_recfield: false,
            };
            max_dno as usize + 1
        ];
        let mut rec_by_dno: HashMap<i32, String> = HashMap::new();
        for datum in &function.datums {
            let dno = datum_dno(datum)? as usize;
            match &datum.node {
                Some(pg::p_lpg_sql_datum::Node::Var(var)) => {
                    datums[dno] = DatumInfo {
                        name: var.refname.clone(),
                        default_query: var.default_val.as_ref().map(|expr| expr.query.clone()),
                        type_name: var.datatype.as_ref().map(|ty| cast_type_name(&ty.typname)),
                        is_recfield: false,
                    };
                }
                Some(pg::p_lpg_sql_datum::Node::Rec(rec)) => {
                    rec_by_dno.insert(rec.dno, rec.refname.clone());
                    datums[dno] = DatumInfo {
                        name: rec.refname.clone(),
                        default_query: None,
                        type_name: None,
                        is_recfield: false,
                    };
                }
                Some(pg::p_lpg_sql_datum::Node::Recfield(field)) => {
                    datums[dno] = DatumInfo {
                        name: field.fieldname.clone(),
                        default_query: None,
                        type_name: None,
                        is_recfield: true,
                    };
                }
                _ => {}
            }
        }
        let mut rec_fields = HashMap::new();
        for datum in &function.datums {
            let Some(pg::p_lpg_sql_datum::Node::Recfield(field)) = &datum.node else {
                continue;
            };
            let slot = field.dno as usize;
            let parent = rec_by_dno.get(&field.recparentno).cloned().ok_or_else(|| {
                unsupported(format!(
                    "PL/pgSQL field {} without a parent record",
                    field.fieldname
                ))
            })?;
            rec_fields.insert((parent.to_ascii_lowercase(), field.fieldname.to_ascii_lowercase()), slot);
        }
        let action = function
            .action
            .ok_or_else(|| unsupported("parse of the PL/pgSQL body: no block"))?;
        Ok(ParsedBody {
            datums,
            rec_fields,
            action,
        })
    }

    struct Interp<'a> {
        connection: &'a Arc<Connection>,
        frame: &'a mut Frame,
        /// Values bound by the last substitution, consumed by the next
        /// `exec_sql`.
        pending_params: Vec<Value>,
    }

    impl Interp<'_> {
        /// Runs one BEGIN...END block: initializes its DECLARE variables,
        /// runs its statements, and offers errors to its EXCEPTION handlers.
        fn exec_block(&mut self, block: &pg::PLpgSqlStmtBlock) -> turso_core::Result<Flow> {
            for &varno in &block.initvarnos {
                let slot = varno as usize;
                if slot >= self.frame.slots.len() {
                    continue;
                }
                if let Some(query) = self.frame.datums[slot].default_query.clone() {
                    let value = self.eval_expr_text(&query)?;
                    self.frame.slots[slot] = value;
                } else {
                    self.frame.slots[slot] = Value::Null;
                }
            }
            match self.exec_stmts(&block.body) {
                Ok(flow) => Ok(flow),
                Err(error) => match &block.exceptions {
                    Some(exceptions) => match handler_action(exceptions, &error) {
                        Some(action) => {
                            self.set_handler_vars(exceptions, &error);
                            self.exec_stmts(action)
                        }
                        None => Err(error),
                    },
                    None => Err(error),
                },
            }
        }

        fn exec_stmts(&mut self, stmts: &[pg::PLpgSqlStmt]) -> turso_core::Result<Flow> {
            for stmt in stmts {
                if let Flow::Return(value) = self.exec_stmt(stmt)? {
                    return Ok(Flow::Return(value));
                }
            }
            Ok(Flow::Normal)
        }

        fn exec_stmt(&mut self, stmt: &pg::PLpgSqlStmt) -> turso_core::Result<Flow> {
            let node = stmt
                .node
                .as_ref()
                .ok_or_else(|| unsupported("an empty PL/pgSQL statement"))?;
            match node {
                pg::p_lpg_sql_stmt::Node::StmtBlock(block) => self.exec_block(block),
                pg::p_lpg_sql_stmt::Node::StmtAssign(assign) => {
                    // The parser stores the whole `target := rhs` text as
                    // the expression; only the right-hand side is evaluated.
                    let value = match assign.expr.as_ref() {
                        Some(expr) => {
                            let rhs = expr
                                .query
                                .split_once(":=")
                                .map_or(expr.query.as_str(), |(_, rhs)| rhs.trim());
                            self.eval_expr_text(rhs)?
                        }
                        None => Value::Null,
                    };
                    let slot = assign.varno as usize;
                    if slot >= self.frame.slots.len() {
                        return Err(unsupported("assignment to an unknown PL/pgSQL variable"));
                    }
                    self.frame.slots[slot] = value;
                    Ok(Flow::Normal)
                }
                pg::p_lpg_sql_stmt::Node::StmtIf(stmt_if) => {
                    if truthy(&self.eval_expr_opt(stmt_if.cond.as_ref())?) {
                        return self.exec_stmts(&stmt_if.then_body);
                    }
                    for elsif in &stmt_if.elsif_list {
                        if truthy(&self.eval_expr_opt(elsif.cond.as_ref())?) {
                            return self.exec_stmts(&elsif.stmts);
                        }
                    }
                    self.exec_stmts(&stmt_if.else_body)
                }
                pg::p_lpg_sql_stmt::Node::StmtRaise(raise) => Err(self.raise_error(raise)?),
                pg::p_lpg_sql_stmt::Node::StmtReturn(ret) => {
                    // `RETURN expr` carries the expression; `RETURN var`
                    // carries only the variable's datum number.
                    let value = match ret.expr.as_ref() {
                        Some(_) => self.eval_expr_opt(ret.expr.as_ref())?,
                        None if ret.retvarno >= 0 => self
                            .frame
                            .slots
                            .get(ret.retvarno as usize)
                            .cloned()
                            .unwrap_or(Value::Null),
                        None => Value::Null,
                    };
                    Ok(Flow::Return(value))
                }
                pg::p_lpg_sql_stmt::Node::StmtExecsql(exec) => {
                    if exec.into {
                        return Err(unsupported("SELECT INTO in a PL/pgSQL body"));
                    }
                    let query = exec
                        .sqlstmt
                        .as_ref()
                        .ok_or_else(|| unsupported("a PL/pgSQL SQL statement"))?
                        .query
                        .clone();
                    self.exec_sql_text(&query)?;
                    Ok(Flow::Normal)
                }
                pg::p_lpg_sql_stmt::Node::StmtPerform(perform) => {
                    let query = perform
                        .expr
                        .as_ref()
                        .ok_or_else(|| unsupported("a PL/pgSQL PERFORM"))?
                        .query
                        .clone();
                    let sql = self.substituted(&query);
                    let head = sql.trim_start().to_ascii_uppercase();
                    if head.starts_with("SELECT")
                        || head.starts_with("WITH")
                        || head.starts_with("VALUES")
                    {
                        self.exec_sql(&sql)?;
                    } else {
                        self.exec_sql(&format!("SELECT {sql}"))?;
                    }
                    Ok(Flow::Normal)
                }
                other => Err(unsupported(format!(
                    "a PL/pgSQL {} statement",
                    stmt_kind_name(other)
                ))),
            }
        }

        fn set_handler_vars(&mut self, exceptions: &pg::PLpgSqlExceptionBlock, error: &LimboError) {
            if exceptions.sqlstate_varno >= 0 {
                let slot = exceptions.sqlstate_varno as usize;
                if slot < self.frame.slots.len() {
                    self.frame.slots[slot] = Value::build_text(error_sqlstate(error));
                }
            }
            if exceptions.sqlerrm_varno >= 0 {
                let slot = exceptions.sqlerrm_varno as usize;
                if slot < self.frame.slots.len() {
                    self.frame.slots[slot] = Value::build_text(error_message(error));
                }
            }
        }

        /// Evaluates an expression as `SELECT <expr>` with the variables
        /// bound, returning the first column of the first row (NULL if none).
        fn eval_expr_text(&mut self, query: &str) -> turso_core::Result<Value> {
            let sql = self.substituted(query);
            let rows = self.exec_sql(&format!("SELECT {sql}"))?;
            Ok(rows
                .first()
                .and_then(|row| row.first().cloned())
                .unwrap_or(Value::Null))
        }

        fn eval_expr_opt(&mut self, expr: Option<&pg::PLpgSqlExpr>) -> turso_core::Result<Value> {
            match expr {
                Some(expr) => self.eval_expr_text(&expr.query),
                None => Ok(Value::Null),
            }
        }

        /// Runs one SQL statement from the body, variables substituted.
        fn exec_sql_text(&mut self, query: &str) -> turso_core::Result<Vec<Vec<Value>>> {
            let sql = self.substituted(query);
            self.exec_sql(&sql)
        }

        fn substituted(&mut self, query: &str) -> String {
            let (sql, _params) = substitute(query, self.frame);
            // The substituted text carries its values in $1..$n; keep them
            // on the frame-adjacent bindings consumed by exec_sql below.
            self.pending_params = _params;
            sql
        }

        /// Parses, translates, and runs `sql` (already substituted) on this
        /// connection, returning its rows.
        fn exec_sql(&mut self, sql: &str) -> turso_core::Result<Vec<Vec<Value>>> {
            let params = std::mem::take(&mut self.pending_params);
            let parsed = turso_pg_parser::parse(sql).map_err(crate::error::sql_parse_error)?;
            let translated = PostgreSQLTranslator::new()
                .translate_with_prereqs(&parsed)
                .map_err(crate::error::sql_parse_error)?;
            for prereq in &translated.prereqs {
                self.run_stmt(prereq.clone(), sql, &[])?;
            }
            let rows = self.run_cmd(translated.cmd, sql, &params)?;
            for postreq in &translated.postreqs {
                self.run_stmt(postreq.clone(), sql, &[])?;
            }
            Ok(rows)
        }

        fn run_stmt(
            &mut self,
            stmt: turso_core::ast::Stmt,
            sql: &str,
            params: &[Value],
        ) -> turso_core::Result<Vec<Vec<Value>>> {
            let mut core_stmt = self
                .connection
                .prepare_translated_cmd(turso_core::ast::Cmd::Stmt(stmt), sql)?;
            bind_params(&mut core_stmt, params)?;
            turso_macros::funnel_bypass!(
                id = "pg-nonblocking-step",
                reason = "the PL/pgSQL interpreter runs body statements synchronously inside the caller's step",
                core_stmt.run_collect_rows()
            )
        }

        fn run_cmd(
            &mut self,
            cmd: turso_core::ast::Cmd,
            sql: &str,
            params: &[Value],
        ) -> turso_core::Result<Vec<Vec<Value>>> {
            let mut core_stmt = self.connection.prepare_translated_cmd(cmd, sql)?;
            bind_params(&mut core_stmt, params)?;
            turso_macros::funnel_bypass!(
                id = "pg-nonblocking-step",
                reason = "the PL/pgSQL interpreter runs body statements synchronously inside the caller's step",
                core_stmt.run_collect_rows()
            )
        }

        /// Builds the error a RAISE statement throws: the message with its
        /// `%` placeholders filled, and DETAIL/HINT/ERRCODE from USING.
        fn raise_error(&mut self, raise: &pg::PLpgSqlStmtRaise) -> turso_core::Result<LimboError> {
            if raise.message.is_empty() && raise.params.is_empty() && raise.condname.is_empty() {
                // A bare RAISE re-raises the caught error; there is none here.
                return Err(unsupported("a bare RAISE in a PL/pgSQL body"));
            }
            let mut values = Vec::new();
            for param in &raise.params {
                values.push(self.eval_expr_opt(Some(param))?);
            }
            let mut message = String::new();
            let mut param_iter = values.iter();
            let mut chars = raise.message.chars();
            while let Some(ch) = chars.next() {
                if ch == '%' {
                    match chars.next() {
                        Some('s') => {
                            if let Some(value) = param_iter.next() {
                                message.push_str(&value_to_text(value));
                            }
                        }
                        Some('%') => message.push('%'),
                        other => {
                            message.push('%');
                            if let Some(other) = other {
                                message.push(other);
                            }
                        }
                    }
                } else {
                    message.push(ch);
                }
            }
            if message.is_empty() {
                message.clone_from(&raise.condname);
            }
            let mut errcode: Option<String> = None;
            let mut detail: Option<String> = None;
            let mut hint: Option<String> = None;
            for option in &raise.options {
                let value = value_to_text(&self.eval_expr_opt(option.expr.as_ref())?);
                match option.opt_type {
                    1 => errcode = Some(value),
                    2 => message = value,
                    3 => detail = Some(value),
                    4 => hint = Some(value),
                    _ => {}
                }
            }
            let sqlstate = match &errcode {
                Some(code) => resolve_errcode(code),
                None => condname_to_sqlstate(&raise.condname).unwrap_or("P0001"),
            };
            Ok(crate::error::dialect_error(sqlstate, message, detail, hint))
        }
    }

    /// Binds `$1..$n` to `params`, in order. The translator numbers these
    /// parameters, so they resolve as `?n` (or by position) rather than by
    /// the `$n` name the SQL text carries.
    fn bind_params(stmt: &mut turso_core::Statement, params: &[Value]) -> turso_core::Result<()> {
        for (index, value) in params.iter().enumerate() {
            let n = index + 1;
            let idx = stmt
                .parameter_index(&format!("${n}"))
                .or_else(|| stmt.parameter_index(&format!("?{n}")))
                .filter(|idx| idx.get() == n)
                .or_else(|| std::num::NonZero::new(n).filter(|_| n <= stmt.parameters_count()))
                .ok_or_else(|| {
                    LimboError::InternalError(format!(
                        "no parameter ${n} in interpreter statement ({} parameters)",
                        stmt.parameters_count()
                    ))
                })?;
            stmt.bind_at(idx, value.clone())?;
        }
        Ok(())
    }

    /// The SQLSTATE a condition name stands for, or a 5-character code as
    /// itself.
    fn condname_to_sqlstate(name: &str) -> Option<&'static str> {
        use turso_pg_catalog::errcodes::*;
        Some(match name {
            "unique_violation" => ERRCODE_UNIQUE_VIOLATION,
            "foreign_key_violation" => ERRCODE_FOREIGN_KEY_VIOLATION,
            "check_violation" => ERRCODE_CHECK_VIOLATION,
            "not_null_violation" => ERRCODE_NOT_NULL_VIOLATION,
            "raise_exception" => ERRCODE_RAISE_EXCEPTION,
            "undefined_table" => ERRCODE_UNDEFINED_TABLE,
            "undefined_column" => ERRCODE_UNDEFINED_COLUMN,
            "syntax_error" => ERRCODE_SYNTAX_ERROR,
            "division_by_zero" => ERRCODE_DIVISION_BY_ZERO,
            "feature_not_supported" => ERRCODE_FEATURE_NOT_SUPPORTED,
            "invalid_parameter_value" => ERRCODE_INVALID_PARAMETER_VALUE,
            "string_data_right_truncation" => ERRCODE_STRING_DATA_RIGHT_TRUNCATION,
            "numeric_value_out_of_range" => ERRCODE_NUMERIC_VALUE_OUT_OF_RANGE,
            "invalid_text_representation" => ERRCODE_INVALID_TEXT_REPRESENTATION,
            _ => return None,
        })
    }

    /// An ERRCODE option's text to a SQLSTATE: a 5-character code as itself
    /// (leaked, as the error type carries a static string), or a condition
    /// name's code.
    fn resolve_errcode(code: &str) -> &'static str {
        if code.len() == 5 && code.bytes().all(|b| b.is_ascii_alphanumeric()) {
            Box::leak(code.to_string().into_boxed_str())
        } else {
            condname_to_sqlstate(code).unwrap_or("XX000")
        }
    }

    /// The handler block of `exceptions` matching `error`, if any.
    fn handler_action<'a>(
        exceptions: &'a pg::PLpgSqlExceptionBlock,
        error: &LimboError,
    ) -> Option<&'a [pg::PLpgSqlStmt]> {
        let sqlstate = error_sqlstate(error);
        for exception in &exceptions.exc_list {
            for condition in &exception.conditions {
                if condition.condname == "OTHERS"
                    || condition.condname == sqlstate
                    || condname_to_sqlstate(&condition.condname) == Some(sqlstate.as_str())
                {
                    return Some(&exception.action);
                }
            }
        }
        None
    }

    fn error_sqlstate(error: &LimboError) -> String {
        crate::error::Error::from(error.clone())
            .sqlstate
            .to_string()
    }

    fn error_message(error: &LimboError) -> String {
        crate::error::Error::from(error.clone()).message.clone()
    }

    fn truthy(value: &Value) -> bool {
        match value {
            Value::Null => false,
            Value::Numeric(turso_core::Numeric::Integer(i)) => *i != 0,
            Value::Numeric(turso_core::Numeric::Float(f)) => *f != 0.0,
            Value::Text(text) => {
                let text = text.as_str();
                matches!(
                    text.to_ascii_lowercase().as_str(),
                    "t" | "true" | "y" | "yes" | "on" | "1"
                )
            }
            Value::Blob(_) => false,
        }
    }

    fn value_to_text(value: &Value) -> String {
        match value {
            Value::Null => String::new(),
            Value::Numeric(turso_core::Numeric::Integer(i)) => i.to_string(),
            Value::Numeric(turso_core::Numeric::Float(f)) => f.to_string(),
            Value::Text(text) => text.as_str().to_string(),
            Value::Blob(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        }
    }

    fn stmt_kind_name(node: &pg::p_lpg_sql_stmt::Node) -> &'static str {
        use pg::p_lpg_sql_stmt::Node;
        match node {
            Node::StmtBlock(_) => "block",
            Node::StmtAssign(_) => "assignment",
            Node::StmtIf(_) => "IF",
            Node::StmtCase(_) => "CASE",
            Node::StmtLoop(_) => "LOOP",
            Node::StmtWhile(_) => "WHILE",
            Node::StmtFori(_) => "FOR",
            Node::StmtFors(_) => "FOR",
            Node::StmtForc(_) => "FOR",
            Node::StmtForeachA(_) => "FOREACH",
            Node::StmtExit(_) => "EXIT",
            Node::StmtReturn(_) => "RETURN",
            Node::StmtReturnNext(_) => "RETURN NEXT",
            Node::StmtReturnQuery(_) => "RETURN QUERY",
            Node::StmtRaise(_) => "RAISE",
            Node::StmtAssert(_) => "ASSERT",
            Node::StmtExecsql(_) => "SQL",
            Node::StmtDynexecute(_) => "EXECUTE",
            Node::StmtDynfors(_) => "FOR (dynamic)",
            Node::StmtGetdiag(_) => "GET DIAGNOSTICS",
            Node::StmtOpen(_) => "OPEN",
            Node::StmtFetch(_) => "FETCH",
            Node::StmtClose(_) => "CLOSE",
            Node::StmtPerform(_) => "PERFORM",
            Node::StmtCall(_) => "CALL",
            Node::StmtCommit(_) => "COMMIT",
            Node::StmtRollback(_) => "ROLLBACK",
        }
    }

    /// Appends bound parameter `$n` for datum `slot` to `out`, cast to the
    /// datum's type when it has one, and records its value.
    fn emit_param(out: &mut String, params: &mut Vec<Value>, frame: &Frame, slot: usize) {
        params.push(frame.slots[slot].clone());
        match &frame.datums[slot].type_name {
            Some(type_name) => out.push_str(&format!("(${})::{type_name}", params.len())),
            None => out.push_str(&format!("${}", params.len())),
        }
    }

    /// A datum's parser type name as a cast target: `_json` (the internal
    /// array name) becomes `json[]`.
    fn cast_type_name(typname: &str) -> String {
        match typname.strip_prefix('_') {
            Some(element) if !element.is_empty() && !typname.contains('.') => {
                format!("{element}[]")
            }
            _ => typname.to_string(),
        }
    }

    /// Replaces references to PL/pgSQL variables in `sql` with `$1..$n`
    /// bound parameters (SPI-style), returning the rewritten SQL and the
    /// values in order. String literals, comments, dollar-quoted strings,
    /// qualified names (`schema.table`, `table.column`), function calls,
    /// and target-list positions (an INSERT column list, an ON CONFLICT
    /// target, a `SET` left-hand side) pass through untouched, as
    /// PostgreSQL substitutes only in expression positions.
    fn substitute(sql: &str, frame: &Frame) -> (String, Vec<Value>) {
        fn ident_start(b: u8) -> bool {
            b.is_ascii_alphabetic() || b == b'_' || b >= 0x80
        }
        fn ident_byte(b: u8) -> bool {
            b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b >= 0x80
        }
        fn next_nonspace(bytes: &[u8], mut i: usize) -> Option<u8> {
            while i < bytes.len() {
                if !bytes[i].is_ascii_whitespace() {
                    return Some(bytes[i]);
                }
                i += 1;
            }
            None
        }
        let bytes = sql.as_bytes();
        let mut out = String::with_capacity(sql.len());
        let mut params: Vec<Value> = Vec::new();
        let mut i = 0;
        // Target-list tracking for the inhibition rules above.
        let mut paren_depth: i32 = 0;
        let mut inhibit_depths: Vec<i32> = Vec::new();
        let mut insert_pending = false;
        let mut conflict_pending = false;
        let mut prev_ident: Option<String> = None;
        let mut stmt_first: Option<String> = None;
        let mut set_clause = false;
        let mut set_lhs_expected = false;
        while i < bytes.len() {
            let b = bytes[i];
            match b {
                b'\'' => {
                    // String literal; backslash escapes only in E'...'.
                    let escaped = i > 0
                        && matches!(bytes[i - 1], b'E' | b'e')
                        && (i < 2 || !ident_byte(bytes[i - 2]));
                    let start = i;
                    i += 1;
                    while i < bytes.len() {
                        if escaped && bytes[i] == b'\\' {
                            i = (i + 2).min(bytes.len());
                        } else if bytes[i] == b'\'' {
                            if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                                i += 2;
                            } else {
                                i += 1;
                                break;
                            }
                        } else {
                            i += 1;
                        }
                    }
                    out.push_str(&sql[start..i]);
                }
                b'"' => {
                    // Quoted identifier: a variable only when its content
                    // names one and it stands alone (not qualified, not a call).
                    let start = i;
                    i += 1;
                    let mut content = String::new();
                    while i < bytes.len() {
                        if bytes[i] == b'"' {
                            if i + 1 < bytes.len() && bytes[i + 1] == b'"' {
                                content.push('"');
                                i += 2;
                            } else {
                                i += 1;
                                break;
                            }
                        } else {
                            let ch = sql[i..].chars().next().unwrap();
                            content.push(ch);
                            i += ch.len_utf8();
                        }
                    }
                    let slot = frame
                        .names
                        .get(&content)
                        .or_else(|| frame.names.get(&content.to_ascii_lowercase()));
                    let qualified = out.trim_end().ends_with('.');
                    let followed = next_nonspace(bytes, i);
                    let inhibited = inhibit_depths.iter().any(|&d| paren_depth >= d);
                    match slot {
                        Some(&slot)
                            if !qualified
                                && !inhibited
                                && followed != Some(b'(')
                                && followed != Some(b'.') =>
                        {
                            emit_param(&mut out, &mut params, frame, slot);
                        }
                        _ => out.push_str(&sql[start..i]),
                    }
                }
                b'-' if i + 1 < bytes.len() && bytes[i + 1] == b'-' => {
                    let start = i;
                    while i < bytes.len() && bytes[i] != b'\n' {
                        i += 1;
                    }
                    out.push_str(&sql[start..i]);
                }
                b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                    let start = i;
                    let mut depth = 0;
                    while i < bytes.len() {
                        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                            depth += 1;
                            i += 2;
                        } else if bytes[i] == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                            depth -= 1;
                            i += 2;
                            if depth == 0 {
                                break;
                            }
                        } else {
                            i += 1;
                        }
                    }
                    out.push_str(&sql[start..i]);
                }
                b'$' => {
                    // Dollar-quoted string, or a bare $ (parameter, operator).
                    let mut j = i + 1;
                    while j < bytes.len() && ident_byte(bytes[j]) && bytes[j] != b'$' {
                        j += 1;
                    }
                    let tag_ok = j < bytes.len()
                        && bytes[j] == b'$'
                        && (j == i + 1 || !bytes[i + 1].is_ascii_digit());
                    match tag_ok.then(|| sql[i..=j].to_string()) {
                        Some(tag) => match sql[j + 1..].find(&tag) {
                            Some(end) => {
                                let stop = j + 1 + end + tag.len();
                                out.push_str(&sql[i..stop]);
                                i = stop;
                            }
                            None => {
                                out.push('$');
                                i += 1;
                            }
                        },
                        None => {
                            out.push('$');
                            i += 1;
                        }
                    }
                }
                b'(' => {
                    paren_depth += 1;
                    if insert_pending || conflict_pending {
                        inhibit_depths.push(paren_depth);
                        insert_pending = false;
                        conflict_pending = false;
                    }
                    out.push('(');
                    i += 1;
                }
                b')' => {
                    if inhibit_depths.last() == Some(&paren_depth) {
                        inhibit_depths.pop();
                    }
                    paren_depth -= 1;
                    out.push(')');
                    i += 1;
                }
                _ if ident_start(b) => {
                    let start = i;
                    while i < bytes.len() && ident_byte(bytes[i]) {
                        i += 1;
                    }
                    let word = &sql[start..i];
                    let lower = word.to_ascii_lowercase();
                    if stmt_first.is_none() {
                        stmt_first = Some(lower.clone());
                    }
                    match lower.as_str() {
                        "insert" => insert_pending = true,
                        "conflict" if prev_ident.as_deref() == Some("on") => {
                            conflict_pending = true
                        }
                        "set" if stmt_first.as_deref() == Some("update") && paren_depth == 0 => {
                            set_clause = true;
                            set_lhs_expected = true;
                        }
                        "where" | "returning" | "from" if paren_depth == 0 => {
                            set_clause = false;
                            set_lhs_expected = false;
                        }
                        _ => {}
                    }
                    let qualified = out.trim_end().ends_with('.');
                    let followed = next_nonspace(bytes, i);
                    if followed == Some(b'.') {
                        let mut j = i + 1;
                        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                            j += 1;
                        }
                        let field_start = j;
                        while j < bytes.len() && ident_byte(bytes[j]) {
                            j += 1;
                        }
                        if field_start < j {
                            let field = sql[field_start..j].to_ascii_lowercase();
                            if let Some(&slot) = frame.rec_fields.get(&(lower.clone(), field)) {
                                emit_param(&mut out, &mut params, frame, slot);
                                i = j;
                                prev_ident = Some(lower);
                                continue;
                            }
                        }
                    }
                    let inhibited = inhibit_depths.iter().any(|&d| paren_depth >= d);
                    let set_lhs = set_clause
                        && paren_depth == 0
                        && set_lhs_expected
                        && followed == Some(b'=');
                    if set_lhs {
                        set_lhs_expected = false;
                    }
                    let slot = frame.names.get(&lower);
                    match slot {
                        Some(&slot)
                            if !qualified
                                && !inhibited
                                && !set_lhs
                                && followed != Some(b'(')
                                && followed != Some(b'.') =>
                        {
                            emit_param(&mut out, &mut params, frame, slot);
                        }
                        _ => out.push_str(word),
                    }
                    prev_ident = Some(lower);
                }
                _ => {
                    let ch = sql[i..].chars().next().unwrap();
                    out.push(ch);
                    i += ch.len_utf8();
                    match ch {
                        ';' => {
                            stmt_first = None;
                            set_clause = false;
                            set_lhs_expected = false;
                            insert_pending = false;
                            conflict_pending = false;
                        }
                        ',' if set_clause && paren_depth == 0 => set_lhs_expected = true,
                        '=' if set_clause => set_lhs_expected = false,
                        _ => {}
                    }
                    if !matches!(ch, '.' | '(' | ')' | ',' | '=' | ';') && !ch.is_ascii_whitespace()
                    {
                        insert_pending = false;
                        conflict_pending = false;
                    }
                }
            }
        }
        (out, params)
    }
}

#[cfg(test)]
mod tests {
    /// Pins the datum layout the interpreter relies on: parameters first in
    /// declaration order, parser type names (`_json` for `json[]`), and
    /// `initvarnos` holding only the block's DECLARE variables.
    #[test]
    fn plpgsql_trigger_body_datums() {
        use turso_pg_parser::pg_query::protobuf::p_lpg_sql_datum::Node;
        let sql = "CREATE FUNCTION notifications_function() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    payload text := NEW.destination_uuid || '::' || NEW.topic;
BEGIN
    PERFORM pg_notify('ch', payload);
    RETURN NEW;
END;
$$";
        let result = turso_pg_parser::pg_query::parse_plpgsql_protobuf(sql).unwrap();
        let function = result.functions[0].function.as_ref().unwrap();
        let names: Vec<_> = function
            .datums
            .iter()
            .enumerate()
            .map(|(i, d)| match &d.node {
                Some(Node::Var(v)) => format!("{i}:var:{}", v.refname),
                Some(Node::Row(r)) => format!("{i}:row:{}", r.refname),
                Some(Node::Rec(r)) => format!("{i}:rec:{}", r.refname),
                Some(Node::Recfield(r)) => format!("{i}:recfield:{}", r.fieldname),
                None => format!("{i}:none"),
            })
            .collect();
        eprintln!("datums: {names:?}");
    }

    #[test]
    fn plpgsql_datum_layout() {
        use turso_pg_parser::pg_query::protobuf::p_lpg_sql_datum::Node;
        let sql = "CREATE FUNCTION probe(a TEXT, b JSON[], c INT4 DEFAULT 3) RETURNS TEXT \
                   LANGUAGE plpgsql AS $$DECLARE v BIGINT := 1; w JSONB; \
                   BEGIN RETURN a; END; $$";
        let result = turso_pg_parser::pg_query::parse_plpgsql_protobuf(sql).unwrap();
        let function = result.functions[0].function.as_ref().unwrap();
        let var = |index: usize| match &function.datums[index].node {
            Some(Node::Var(var)) => var,
            other => panic!("datum {index} is not a variable: {other:?}"),
        };
        assert_eq!(var(0).refname, "a");
        assert_eq!(var(0).datatype.as_ref().unwrap().typname, "text");
        assert_eq!(var(1).refname, "b");
        assert_eq!(var(1).datatype.as_ref().unwrap().typname, "_json");
        assert_eq!(var(2).refname, "c");
        assert_eq!(var(4).refname, "v");
        assert_eq!(function.action.as_ref().unwrap().initvarnos, vec![4, 5]);
    }
}
