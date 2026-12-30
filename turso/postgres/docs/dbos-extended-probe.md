# DBOS extended probe results (tursopg)

Tracks [bristol-ventures#136](https://github.com/SanhedrinTech/bristol-ventures/issues/136). Run the harness in [`../dbos_tursopg_probe/README.md`](../dbos_tursopg_probe/README.md) against a release `tursopg` build from this fork. Wire-level and SQL-shape checks are in `cargo test -p turso_pg_tests dbos_compat` and `cargo test -p turso_pg_server plpgsql_after_insert_trigger_pg_notify_reaches_listener`.

| Scenario | Integration test | E2E probe line | Notes |
| --- | --- | --- | --- |
| Launch + migrations | — | `LAUNCH_OK` | Both `PROBE_LISTEN=true/false` |
| Baseline workflow (5+6) | — | `WORKFLOW_OK` | |
| LISTEN receives NOTIFY | `notify_reaches_a_listening_connection` | `NOTIFY_LISTENER_OK` | Trigger path: `plpgsql_after_insert_trigger_pg_notify_reaches_listener` |
| Queue enqueue (API) | — | `QUEUE_API_OK` | |
| Queue enqueue (SQL `dbos.enqueue_workflow`) | `sql_enqueue_workflow_named_argument_fills_defaults` (shape) | `QUEUE_SQL_OK` | Named args in probe use positional SQL |
| send / recv | — | `MESSAGE_SEND_RECV_OK` | |
| `FOR UPDATE SKIP LOCKED` dequeue | `row_lock_skip_locked_workers_claim_distinct_rows` | `QUEUE_SKIP_LOCKED_OK` | |
| Crash mid-workflow + resume | — | `CRASH_RECOVERY_OK` | Two-phase with `PROBE_CRASH=1` |
| Schedules / cron / debounce | — | not run | Out of scope for automated probe |
| Multi-executor races | — | not run | Needs two OS processes |

## E2E results (fork `dbos-support` @ workspace commit, `tursopg` release on 127.0.0.1:5442)

Probe built with DBOS 0.7 (`rustup toolchain install 1.99.0`).

| Line | `listen=false` | `listen=true` |
| --- | --- | --- |
| `LAUNCH_OK` | PASS | PASS |
| `WORKFLOW_OK result=11` | PASS | PASS |
| `NOTIFY_LISTENER_OK` | skipped | PASS |
| `QUEUE_API_OK` | PASS | PASS |
| `QUEUE_SQL_OK` | PASS | PASS |
| `MESSAGE_SEND_RECV_OK` | PASS | PASS |
| `QUEUE_SKIP_LOCKED_OK` | PASS | PASS |
| `CRASH_RECOVERY_OK` | manual (two-phase `PROBE_CRASH=1`; see probe README) | — |

Integration: `cargo test -p turso_pg_tests dbos_compat` (11 tests) and `cargo test -p turso_pg_server plpgsql_after_insert_trigger_pg_notify_reaches_listener` — PASS.