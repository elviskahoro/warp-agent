//! Tests of PL/pgSQL functions interpreted at call time: the dbos shapes
//! (validation RAISE, DECLARE defaults, INSERT ... ON CONFLICT, and
//! EXCEPTION handlers that re-raise with a new message).

use super::cross_schema_foreign_keys::rows;
use crate::common::TempDatabase;

#[turso_macros::test]
fn plpgsql_function_runs_its_body(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute("CREATE TABLE notes (id text PRIMARY KEY, body text, n int)")
        .unwrap();
    conn.execute(
        "CREATE FUNCTION add_note(note_id TEXT, body TEXT DEFAULT 'empty') RETURNS TEXT \
         LANGUAGE plpgsql AS $$\n\
         DECLARE\n\
             v_count INT := 0;\n\
         BEGIN\n\
             IF note_id IS NULL OR note_id = '' THEN\n\
                 RAISE EXCEPTION 'note id cannot be empty';\n\
             END IF;\n\
             v_count := v_count + 1;\n\
             INSERT INTO notes (id, body, n) VALUES (note_id, body, v_count)\n\
             ON CONFLICT (id) DO UPDATE SET n = notes.n + 1;\n\
             RETURN note_id;\n\
         EXCEPTION\n\
             WHEN unique_violation THEN\n\
                 RAISE EXCEPTION 'DBOS duplicate note'\n\
                     USING DETAIL = format('Note %s already exists', note_id),\n\
                         ERRCODE = 'unique_violation';\n\
         END;\n\
         $$",
    )
    .unwrap();
    // Defaults and DECLARE defaults apply; the returned id comes back.
    assert_eq!(rows(&conn, "SELECT add_note('a', 'hello')"), "a");
    assert_eq!(rows(&conn, "SELECT id, body, n FROM notes"), "a|hello|1");
    assert_eq!(rows(&conn, "SELECT add_note('b')"), "b");
    assert_eq!(
        rows(&conn, "SELECT body FROM notes WHERE id = 'b'"),
        "empty"
    );
    // Validation RAISE: P0001 with the body's message.
    let error = conn.execute("SELECT add_note('')").unwrap_err();
    assert!(
        error.to_string().contains("note id cannot be empty"),
        "{error}"
    );
    // A PERFORM-less second call takes the ON CONFLICT path, not the handler.
    assert_eq!(rows(&conn, "SELECT add_note('a', 'again')"), "a");
    assert_eq!(
        rows(&conn, "SELECT body, n FROM notes WHERE id = 'a'"),
        "hello|2"
    );
}

/// The dbos-rust `enqueue_workflow` (migration 132) and `send_message`
/// (migration 130) bodies, verbatim except for schema qualification, run
/// against minimal tables with the columns they touch.
#[turso_macros::test]
fn plpgsql_dbos_enqueue_and_send_message(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute(
        "CREATE TABLE workflow_status (
             workflow_uuid TEXT PRIMARY KEY, status TEXT, name TEXT,
             class_name TEXT, config_name TEXT, queue_name TEXT,
             deduplication_id TEXT, priority INT, queue_partition_key TEXT,
             application_version TEXT, recovery_attempts INT,
             workflow_timeout_ms BIGINT, workflow_deadline_epoch_ms BIGINT,
             parent_workflow_id TEXT, owner_xid TEXT, serialization TEXT,
             authenticated_user TEXT, authenticated_roles TEXT,
             delay_until_epoch_ms BIGINT, application_name TEXT,
             suspend_key TEXT,
             created_at BIGINT DEFAULT 1, updated_at BIGINT DEFAULT 1)",
    )
    .unwrap();
    conn.execute("CREATE TABLE workflow_input (workflow_uuid TEXT PRIMARY KEY, inputs TEXT)")
        .unwrap();
    conn.execute(
        "CREATE TABLE notifications (
             destination_uuid TEXT REFERENCES workflow_status(workflow_uuid),
             topic TEXT, message TEXT, message_uuid TEXT PRIMARY KEY,
             serialization TEXT)",
    )
    .unwrap();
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
         ) RETURNS TEXT AS $$\n\
         DECLARE\n\
             v_workflow_id TEXT;\n\
             v_serialized_inputs TEXT;\n\
             v_owner_xid TEXT;\n\
             v_recovery_attempts INT4 := 0;\n\
             v_priority INT4;\n\
             v_status TEXT;\n\
         BEGIN\n\
             IF workflow_name IS NULL OR workflow_name = '' THEN\n\
                 RAISE EXCEPTION 'Workflow name cannot be null or empty';\n\
             END IF;\n\
             IF queue_name IS NULL OR queue_name = '' THEN\n\
                 RAISE EXCEPTION 'Queue name cannot be null or empty';\n\
             END IF;\n\
             IF named_args IS NOT NULL AND jsonb_typeof(named_args::jsonb) != 'object' THEN\n\
                 RAISE EXCEPTION 'Named args must be a JSON object';\n\
             END IF;\n\
             IF workflow_id IS NOT NULL AND workflow_id = '' THEN\n\
                 RAISE EXCEPTION 'Workflow ID cannot be an empty string if provided.';\n\
             END IF;\n\
             IF delay_until_epoch_ms IS NOT NULL AND delay_until_epoch_ms < 0 THEN\n\
                 RAISE EXCEPTION 'delay_until_epoch_ms must be >= 0';\n\
             END IF;\n\
             v_workflow_id := COALESCE(workflow_id, gen_random_uuid()::TEXT);\n\
             v_owner_xid := gen_random_uuid()::TEXT;\n\
             v_priority := COALESCE(priority, 0);\n\
             v_serialized_inputs := json_build_object(\n\
                 'positionalArgs', positional_args,\n\
                 'namedArgs', named_args\n\
             )::TEXT;\n\
             v_status := CASE WHEN delay_until_epoch_ms IS NULL THEN 'ENQUEUED' ELSE 'DELAYED' END;\n\
             INSERT INTO workflow_status (\n\
                 workflow_uuid, status, name, class_name, config_name,\n\
                 queue_name, deduplication_id, priority, queue_partition_key,\n\
                 application_version, recovery_attempts,\n\
                 workflow_timeout_ms, workflow_deadline_epoch_ms,\n\
                 parent_workflow_id, owner_xid, serialization,\n\
                 authenticated_user, authenticated_roles,\n\
                 delay_until_epoch_ms, application_name\n\
             ) VALUES (\n\
                 v_workflow_id, v_status, workflow_name, class_name, config_name,\n\
                 queue_name, deduplication_id, v_priority, queue_partition_key,\n\
                 app_version, v_recovery_attempts,\n\
                 timeout_ms, deadline_epoch_ms,\n\
                 NULL, v_owner_xid, 'portable_json',\n\
                 authenticated_user, authenticated_roles,\n\
                 delay_until_epoch_ms, application_name\n\
             )\n\
             ON CONFLICT (workflow_uuid) DO UPDATE SET updated_at = EXCLUDED.updated_at;\n\
             INSERT INTO workflow_input (workflow_uuid, inputs)\n\
             VALUES (v_workflow_id, v_serialized_inputs)\n\
             ON CONFLICT (workflow_uuid) DO NOTHING;\n\
             RETURN v_workflow_id;\n\
         EXCEPTION\n\
             WHEN unique_violation THEN\n\
                 RAISE EXCEPTION 'DBOS queue duplicated'\n\
                     USING DETAIL = format('Workflow %s with queue %s and deduplication ID %s already exists', v_workflow_id, queue_name, deduplication_id),\n\
                         ERRCODE = 'unique_violation';\n\
         END;\n\
         $$ LANGUAGE plpgsql",
    )
    .unwrap();
    conn.execute(
        "CREATE FUNCTION send_message(\n\
             destination_id TEXT, message JSON,\n\
             topic TEXT DEFAULT NULL, message_id TEXT DEFAULT NULL\n\
         ) RETURNS VOID AS $$\n\
         DECLARE\n\
             v_topic TEXT := COALESCE(topic, '__null__topic__');\n\
             v_message_id TEXT := COALESCE(message_id, gen_random_uuid()::TEXT);\n\
         BEGIN\n\
             INSERT INTO notifications (destination_uuid, topic, message, message_uuid, serialization)\n\
             VALUES (destination_id, v_topic, message, v_message_id, 'portable_json')\n\
             ON CONFLICT (message_uuid) DO NOTHING;\n\
             UPDATE workflow_status\n\
             SET delay_until_epoch_ms = CASE WHEN status = 'SUSPENDED' THEN 0 ELSE delay_until_epoch_ms END\n\
             WHERE workflow_uuid = destination_id AND suspend_key = v_topic;\n\
         EXCEPTION\n\
             WHEN foreign_key_violation THEN\n\
                 RAISE EXCEPTION 'DBOS non-existent workflow'\n\
                     USING DETAIL = format('Destination workflow %s does not exist', destination_id),\n\
                         ERRCODE = 'foreign_key_violation';\n\
         END;\n\
         $$ LANGUAGE plpgsql",
    )
    .unwrap();
    // Enqueue with an explicit id; column defaults supply created_at.
    assert_eq!(
        rows(
            &conn,
            "SELECT enqueue_workflow('my_wf', 'q1', ARRAY['{\"a\":1}']::JSON[], '{}'::JSON, NULL, NULL, 'wf-1')"
        ),
        "wf-1"
    );
    assert_eq!(
        rows(
            &conn,
            "SELECT status, priority FROM workflow_status WHERE workflow_uuid = 'wf-1'"
        ),
        "ENQUEUED|0"
    );
    assert_eq!(
        rows(
            &conn,
            "SELECT inputs FROM workflow_input WHERE workflow_uuid = 'wf-1'"
        ),
        "{\"positionalArgs\" : [{\"a\":1}], \"namedArgs\" : {}}"
    );
    // send_message with omitted trailing defaults.
    conn.execute("SELECT send_message('wf-1', '{\"x\":2}'::JSON)")
        .unwrap();
    assert_eq!(
        rows(
            &conn,
            "SELECT topic, message, serialization FROM notifications"
        ),
        "__null__topic__|{\"x\":2}|portable_json"
    );
    // A message to a missing workflow is caught and re-raised as 23503.
    let error = conn
        .prepare("SELECT send_message('nope', '{}'::JSON)")
        .unwrap()
        .run_collect_rows()
        .unwrap_err();
    let debug = format!("{error:?}");
    assert!(debug.contains("DBOS non-existent workflow"), "{debug}");
    assert!(debug.contains("23503"), "{debug}");
    assert!(
        debug.contains("Destination workflow nope does not exist"),
        "{debug}"
    );
}

/// Regression for fork fix 7168fa1 (SanhedrinTech/bristol-ventures#137): scanning
/// `pg_proc` must not panic when a user function has DEFAULT parameters. DBOS
/// `enqueue_workflow` has fifteen trailing defaults after two required args.
#[turso_macros::test]
fn pg_proc_lists_default_parameters_for_plpgsql_functions(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute(
        "CREATE FUNCTION with_defaults(
             required int,
             opt_a text DEFAULT 'a',
             opt_b int DEFAULT 42
         ) RETURNS int LANGUAGE plpgsql AS $$
         BEGIN RETURN COALESCE(opt_b, 0); END;
         $$",
    )
    .unwrap();
    assert_eq!(
        rows(
            &conn,
            "SELECT proname, pronargs::text, pronargdefaults::text \
             FROM pg_proc WHERE proname = 'with_defaults'"
        ),
        "with_defaults|3|2"
    );
    let proargdefaults = rows(
        &conn,
        "SELECT proargdefaults FROM pg_proc WHERE proname = 'with_defaults'",
    );
    assert!(
        proargdefaults.contains("42") && proargdefaults.contains("'a'"),
        "proargdefaults text: {proargdefaults}"
    );
    // A full-table read is what used to panic before 7168fa1.
    assert!(
        rows(
            &conn,
            "SELECT count(*)::text FROM pg_proc WHERE pronargdefaults > 0"
        )
        .parse::<i64>()
        .unwrap()
            >= 1
    );
    assert_eq!(rows(&conn, "SELECT with_defaults(1)"), "42");

    conn.execute(
        "CREATE FUNCTION dbos_default_shape(
             required_a int,
             required_b int,
             d1 int DEFAULT 1,
             d2 int DEFAULT 2,
             d3 int DEFAULT 3,
             d4 int DEFAULT 4,
             d5 int DEFAULT 5,
             d6 int DEFAULT 6,
             d7 int DEFAULT 7,
             d8 int DEFAULT 8,
             d9 int DEFAULT 9,
             d10 int DEFAULT 10,
             d11 int DEFAULT 11,
             d12 int DEFAULT 12,
             d13 int DEFAULT 13,
             d14 int DEFAULT 14,
             d15 int DEFAULT 15
         ) RETURNS int LANGUAGE plpgsql AS $$
         BEGIN RETURN d15; END;
         $$",
    )
    .unwrap();
    assert_eq!(
        rows(
            &conn,
            "SELECT pronargs::text, pronargdefaults::text \
             FROM pg_proc WHERE proname = 'dbos_default_shape'"
        ),
        "17|15"
    );
}

/// Named notation for a trailing argument (`workflow_id := ...`) must parse and
/// run like a positional call (dbos-on-turso issue #134).
#[turso_macros::test]
fn plpgsql_function_accepts_named_notation_in_calls(db: TempDatabase) {
    let conn = db.connect_postgres();
    conn.execute(
        "CREATE FUNCTION pick(
             required int,
             label text DEFAULT 'none',
             tag int DEFAULT 0
         ) RETURNS text LANGUAGE plpgsql AS $$
         BEGIN RETURN label || ':' || tag::text; END;
         $$",
    )
    .unwrap();
    assert_eq!(rows(&conn, "SELECT pick(1, tag := 7)"), "none:7");
    assert_eq!(rows(&conn, "SELECT pick(1, label := 'x', tag := 3)"), "x:3");
}
