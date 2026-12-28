---
name: dbos-turso-compat-check
description: Verify whether the elviskahoro Turso fork (tursopg / dbos-support) still works with the elviskahoro dbos-rust fork in warp-agent. Use whenever the user asks if DBOS and Turso are compatible, if the forks work together, dbos-rust on tursopg, DBOS-on-turso status, or before/after subtree pulls of turso/ or dbos-rust/.
---

# DBOS × Turso compatibility check

## What “working” means in this repo

`warp-agent` ships three subtrees (`README.md`):

| Path | Fork | Role |
| --- | --- | --- |
| `turso/` | `elviskahoro/turso@dbos-support` | PostgreSQL frontend **`tursopg`** — must satisfy DBOS SQL/wire behavior |
| `dbos-rust/` | `elviskahoro/dbos-transact-rust@main` | **DBOS Transact (Rust)** SDK |
| `warp/` | agent UI/runtime (not part of this check unless asked) |

**Compatibility is not “dbos-rust `cargo test` green.”** That suite starts **stock Postgres in Docker** via testcontainers. It proves the SDK is healthy; it does **not** prove tursopg.

**Compatibility here means:** Turso’s DBOS-oriented probes pass — in-process PostgreSQL SQL against tursopg, plus wire-protocol server tests for LISTEN/NOTIFY and autocommit persistence.

Full DBOS `launch()` against a long-lived `tursopg` process is a separate, heavier step (often a local probe under `.context/tmp/`). The tiers below are what agents should run in cloud workspaces.

## Fast path (recommended)

From the **repo root**:

```bash
chmod +x ./script/check_dbos_turso_compat.sh   # once, if needed
./script/check_dbos_turso_compat.sh standard
```

Tiers:

| Level | What runs | When to use |
| --- | --- | --- |
| `quick` | `turso_pg_tests` filter `dbos_compat` | After small tursopg changes |
| `standard` | `quick` + `plpgsql_dbos_enqueue_and_send_message` + `turso_pg_server` NOTIFY/autocommit wire tests | Default before PR / after subtree pull |
| `full` | `standard` + one dbos-rust `sysdb` listener test on Docker Postgres | SDK regression; needs Docker |

**Toolchain:** `cargo` must be on `PATH`. On Amazon Linux 2023 (Conductor VMs): `sudo dnf install -y rust cargo`. Prefer **cargo** over `./script/blaze-tursopg` for this check — probes do not need a `tursopg` release binary.

**Conductor VMs:** Landlock is often missing; Blaze may route through RWX. The check script uses **cargo** inside `turso/` only.

## Manual equivalents

All commands run with `cd turso` unless noted.

### Tier 1 — SQL probes (in-process)

```bash
cargo test -p turso_pg_tests dbos_compat
```

Source: `turso/postgres/tests/integration/postgres/dbos_compat.rs` (issues #134–#136: autocommit, `FOR UPDATE SKIP LOCKED`, triggers/`pg_notify`, advisory locks, queue claim SQL, etc.).

### Tier 2 — DBOS migration-shaped PL/pgSQL

```bash
cargo test -p turso_pg_tests plpgsql_dbos_enqueue_and_send_message
```

Source: `turso/postgres/tests/integration/postgres/plpgsql.rs` (bodies aligned with dbos-rust migrations 130/132).

### Tier 3 — Wire protocol (embedded server)

```bash
cargo test -p turso_pg_server notify_reaches_a_listening_connection
cargo test -p turso_pg_server autocommit_simple_query_writes_persist_after_reconnect
```

Source: `turso/postgres/server/tests/sessions.rs`.

### Tier 4 — dbos-rust SDK (not tursopg)

Requires Docker:

```bash
cd dbos-rust
cargo test --all-features --test sysdb a_listener_delivers_a_message_sooner_than_the_interval_allows
```

See `dbos-rust/DEVELOPING.md` for the full suite.

## How to report results

In your **final message** to the user, include:

1. **Verdict:** working / not working / partially working (which tier failed).
2. **Evidence:** paste the failing test name and the error snippet (not the whole compile log unless compile failed).
3. **Scope:** clarify whether failure is tursopg (tier 1–3) or stock Postgres SDK (tier 4).
4. **Next step:** if tier 1–3 failed, fix in `elviskahoro/turso` (`dbos-support` branch per `turso/AGENTS.md`) and extend `dbos_compat.rs` or `plpgsql.rs` for new DBOS behavior — do not add one-off scripts without tests.

## When compatibility breaks

1. Read the failing assertion — map it to a DBOS feature (queues, listen/notify, locks, plpgsql, bindings).
2. Search probes: `rg dbos turso/postgres/tests turso/postgres/server/tests`.
3. Fix tursopg under `turso/postgres/`; keep `main` and `dbos-support` in sync on the Turso fork when publishing fixes (`turso/AGENTS.md`).
4. Re-run `./script/check_dbos_turso_compat.sh standard`.

## Optional: live DBOS against running tursopg

Not automated in this repo yet (`turso/AGENTS.md` mentions a `dbos-tursopg-probe` harness that may live only under `.context/tmp/`). If the user needs true `DBOS::launch()` against wire tursopg:

1. Build server: `./script/blaze-tursopg` or `cd turso && cargo build -p tursopg` (and any wire server binary your branch documents).
2. Set `DBOS_SYSTEM_DATABASE_URL` to a Postgres URL pointing at that server (`dbos-rust/crates/dbos` — `SYSTEM_DATABASE_URL_ENV`).
3. Run a minimal workflow or the probe crate; set `PROBE_LISTEN=true` if exercising LISTEN/NOTIFY.

Document outcomes in the PR; add a permanent test in tier 1–3 when the scenario is stable.

## Related docs

- `README.md` — subtree remotes (`tursofork`, `dbosfork`)
- `turso/AGENTS.md` — DBOS on tursopg section
- `AGENTS.md` — Blaze vs cargo on Conductor