//! DBOS-on-tursopg compatibility probes (issues #134–#136).

use crate::common::TempDatabase;
use std::num::NonZero;
use turso_core::Value;
use turso_pg::Connection;

fn rows(conn: &Connection, sql: &str) -> Vec<Vec<Value>> {
    conn.prepare(sql).unwrap().run_collect_rows().unwrap()
}

/// Issue #134: autocommit simple-query writes must survive reconnect.
#[turso_macros::test]
fn autocommit_writes_persist_after_reconnect(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute("CREATE TABLE ac_probe (id int PRIMARY KEY, v int)")
        .unwrap();
    conn.execute("INSERT INTO ac_probe VALUES (1, 42)")
        .unwrap();
    drop(conn);

    let conn = db.connect_postgres();
    assert_eq!(
        rows(&conn, "SELECT v FROM ac_probe WHERE id = 1"),
        [[Value::from_i64(42)]]
    );
}

/// Issue #135 (PostgreSQL: two SKIP LOCKED workers get different rows).
#[turso_macros::test]
fn row_lock_skip_locked_workers_claim_distinct_rows(db: TempDatabase) {
    let writer = db.connect_postgres();
    writer
        .execute("CREATE TABLE queue (id int PRIMARY KEY, payload text)")
        .unwrap();
    for id in 1..=5 {
        writer
            .execute(format!(
                "INSERT INTO queue VALUES ({id}, 'job-{id}')"
            ))
            .unwrap();
    }
    let a = db.connect_postgres();
    let b = db.connect_postgres();
    a.execute("BEGIN").unwrap();
    b.execute("BEGIN").unwrap();
    let claim = "SELECT id FROM queue ORDER BY id FOR UPDATE SKIP LOCKED LIMIT 1";
    let id_a = rows(&a, claim)[0][0].to_string();
    let id_b = rows(&b, claim)[0][0].to_string();
    assert_ne!(
        id_a, id_b,
        "FOR UPDATE SKIP LOCKED should give each transaction a different row"
    );
}

/// Issue #135: NOWAIT must error when another session holds `FOR UPDATE` on the row.
#[turso_macros::test]
fn row_lock_nowait_fails_when_row_already_locked(db: TempDatabase) {
    let writer = db.connect_postgres();
    writer
        .execute("CREATE TABLE queue (id int PRIMARY KEY, payload text)")
        .unwrap();
    writer
        .execute("INSERT INTO queue VALUES (1, 'job-1')")
        .unwrap();
    let holder = db.connect_postgres();
    let waiter = db.connect_postgres();
    holder.execute("BEGIN").unwrap();
    holder
        .execute("SELECT id FROM queue WHERE id = 1 FOR UPDATE")
        .unwrap();
    waiter.execute("BEGIN").unwrap();
    let err = waiter
        .prepare("SELECT id FROM queue WHERE id = 1 FOR UPDATE NOWAIT")
        .unwrap()
        .run_collect_rows()
        .unwrap_err();
    assert!(
        err.to_string().contains("could not obtain lock"),
        "expected lock_not_available, got: {err}"
    );
}

/// DBOS listen-notify migrations install AFTER INSERT triggers that call `pg_notify`.
#[turso_macros::test]
fn after_insert_row_trigger_runs_plpgsql(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute("CREATE TABLE dbos_notify_t (destination_uuid text, topic text)")
        .unwrap();
    conn.execute(
        "CREATE FUNCTION dbos_notify_t_function() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM pg_notify('dbos_notifications_channel', NEW.destination_uuid || '::' || NEW.topic);
    RETURN NEW;
END;
$$",
    )
    .unwrap();
    conn.execute(
        "CREATE TRIGGER dbos_notify_t_trigger AFTER INSERT ON dbos_notify_t \
         FOR EACH ROW EXECUTE FUNCTION dbos_notify_t_function()",
    )
    .unwrap();
    conn.execute("INSERT INTO dbos_notify_t VALUES ('dest', 'topic')")
        .unwrap();
}

/// Migration 44 drops NOTIFY triggers on `workflow_events`; the trigger must leave the catalog.
#[turso_macros::test]
fn drop_trigger_stops_after_insert_fire(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute("CREATE TABLE dbos_evt_t (k int primary key)")
        .unwrap();
    conn.execute(
        "CREATE FUNCTION dbos_evt_fn() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'trigger still fired';
END;
$$",
    )
    .unwrap();
    conn.execute(
        "CREATE TRIGGER dbos_evt_tr AFTER INSERT ON dbos_evt_t \
         FOR EACH ROW EXECUTE FUNCTION dbos_evt_fn()",
    )
    .unwrap();
    conn.execute("DROP TRIGGER dbos_evt_tr ON dbos_evt_t")
        .unwrap();
    conn.execute("DROP FUNCTION dbos_evt_fn()")
        .unwrap();
    conn.execute("INSERT INTO dbos_evt_t VALUES (1)")
        .unwrap();
}

/// SQL `enqueue_workflow(..., workflow_id := ...)` relies on fifteen trailing DEFAULTs.
#[turso_macros::test]
fn sql_enqueue_workflow_named_argument_fills_defaults(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute(
        "CREATE FUNCTION enqueue_workflow(
             workflow_name TEXT, queue_name TEXT,
             positional_args JSON[] DEFAULT ARRAY[]::JSON[],
             named_args JSON DEFAULT '{}'::JSON,
             class_name TEXT DEFAULT NULL, config_name TEXT DEFAULT NULL,
             workflow_id TEXT DEFAULT NULL, app_version TEXT DEFAULT NULL,
             timeout_ms BIGINT DEFAULT NULL, deadline_epoch_ms BIGINT DEFAULT NULL,
             deduplication_id TEXT DEFAULT NULL, priority INT4 DEFAULT NULL,
             queue_partition_key TEXT DEFAULT NULL,
             authenticated_user TEXT DEFAULT NULL,
             authenticated_roles TEXT DEFAULT NULL,
             delay_until_epoch_ms BIGINT DEFAULT NULL,
             application_name TEXT DEFAULT NULL
         ) RETURNS TEXT LANGUAGE plpgsql AS $$
         BEGIN RETURN COALESCE(workflow_id, 'generated'); END;
         $$",
    )
    .unwrap();
    assert_eq!(
        rows(
            &conn,
            "SELECT enqueue_workflow('probe-wf', 'demo-queue', workflow_id := 'sql-named-wf')",
        ),
        [[Value::build_text("sql-named-wf")]]
    );
}

/// DBOS batches rows with `unnest` over several parallel arrays.
#[turso_macros::test]
fn dbos_parallel_unnest_zip_arrays(db: TempDatabase) {
    let conn = db.connect_postgres();
    assert_eq!(
        rows(
            &conn,
            "SELECT x, y FROM unnest(ARRAY['a', 'b']::text[], ARRAY['1', '2']::text[]) AS t(x, y) ORDER BY x",
        ),
        [
            [Value::build_text("a"), Value::build_text("1")],
            [Value::build_text("b"), Value::build_text("2")],
        ]
    );
}

/// dbos-mojo serializes schema migrations with `pg_advisory_xact_lock(7283001)`.
#[turso_macros::test]
fn pg_advisory_xact_lock_is_available(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute("BEGIN").unwrap();
    rows(&conn, "SELECT pg_advisory_xact_lock(7283001::bigint)");
    conn.execute("COMMIT").unwrap();
}

/// Catalog lists session and xact advisory helpers; each internal `prosrc` must resolve.
#[turso_macros::test]
fn advisory_lock_functions_are_wired(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute("BEGIN").unwrap();
  rows(&conn, "SELECT pg_advisory_xact_lock(1, 2)");
    rows(&conn, "SELECT pg_try_advisory_xact_lock_shared(3::bigint)");
    rows(&conn, "SELECT pg_try_advisory_lock(4, 5)");
    conn.execute("COMMIT").unwrap();
    rows(&conn, "SELECT pg_advisory_unlock_all()");
}

/// DBOS background jobs and rate-limited queue claims use `pg_try_advisory_xact_lock`.
#[turso_macros::test]
fn pg_try_advisory_xact_lock_is_available(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute("BEGIN").unwrap();
    assert_eq!(
        rows(&conn, "SELECT pg_try_advisory_xact_lock(4242::bigint)"),
        [[Value::from_i64(1)]]
    );
    conn.execute("COMMIT").unwrap();
}

/// DBOS queue claims open transactions with `BEGIN ISOLATION LEVEL READ COMMITTED`.
#[turso_macros::test]
fn dbos_queue_claim_uses_read_committed_transaction(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute("BEGIN ISOLATION LEVEL READ COMMITTED").unwrap();
    assert_eq!(
        rows(&conn, "SELECT 1"),
        [[Value::from_i64(1)]]
    );
    conn.execute("COMMIT").unwrap();
}

/// DBOS dequeue SQL scopes rows with `($1::text IS NULL OR application_name = $1 OR ...)`.
#[turso_macros::test]
fn dbos_application_scope_predicate_accepts_text_parameter(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute("CREATE TABLE ws (application_name text)").unwrap();
    conn.execute("INSERT INTO ws VALUES ('probe-app')")
        .unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT 1 FROM ws WHERE ($1::text IS NULL OR application_name = $1 OR application_name IS NULL)",
        )
        .unwrap();
    stmt.bind_at(NonZero::new(1).unwrap(), Value::build_text("probe-app"))
        .unwrap();
    let rows = stmt.run_collect_rows().unwrap();
    assert_eq!(rows.len(), 1);
}

/// DBOS claim UPDATE: `ANY($5::text[])` plus `application_scope` on `$1`.
#[turso_macros::test]
fn dbos_queue_claim_update_with_text_array_parameter(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute(
        "CREATE TABLE ws (
            workflow_uuid text PRIMARY KEY,
            status text,
            executor_id text,
            application_version text,
            application_name text,
            rate_limited boolean,
            owner_xid bigint
        )",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO ws VALUES (
            'on-queue', 'ENQUEUED', NULL, 'probe-queue-1.0.0', 'probe-queue', false, NULL
        )",
    )
    .unwrap();
    let sql = "UPDATE ws SET status = 'PENDING', executor_id = $2, application_version = $3, \
               owner_xid = $6, rate_limited = $4::boolean, \
               application_name = COALESCE(application_name, $1) \
               WHERE workflow_uuid = ANY($5::text[]) AND status = 'ENQUEUED' \
                 AND ($1::text IS NULL OR application_name = $1 OR application_name IS NULL) \
               RETURNING workflow_uuid";
    let mut stmt = conn.prepare(sql).unwrap();
    stmt.bind_at(NonZero::new(1).unwrap(), Value::build_text("probe-queue"))
        .unwrap();
    stmt.bind_at(NonZero::new(2).unwrap(), Value::build_text("exec-1"))
        .unwrap();
    stmt.bind_at(
        NonZero::new(3).unwrap(),
        Value::build_text("probe-queue-1.0.0"),
    )
    .unwrap();
    stmt.bind_at(NonZero::new(4).unwrap(), Value::build_text("false"))
        .unwrap();
    stmt.bind_at(NonZero::new(5).unwrap(), Value::build_text("{on-queue}"))
        .unwrap();
    stmt.bind_at(NonZero::new(6).unwrap(), Value::from_i64(42))
        .unwrap();
    let claimed = stmt.run_collect_rows().unwrap();
    assert_eq!(claimed, [[Value::build_text("on-queue")]]);
}

/// DBOS migrations fire `pg_notify` from triggers; the function and statement must run.
#[turso_macros::test]
fn notify_and_pg_notify_execute_without_error(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute("NOTIFY dbos_notifications_channel, 'probe'")
        .unwrap();
    conn.execute("SELECT pg_notify('dbos_workflow_events_channel', 'id::key')")
        .unwrap();
}