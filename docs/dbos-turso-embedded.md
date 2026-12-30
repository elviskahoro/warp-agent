# DBOS + embedded Turso (tursopg) in warp-agent

This document is for **agents** working in `warp-agent`. It explains how the two forks fit together and how to verify them.

## Stack layout

```
warp-agent/
├── turso/              elviskahoro/turso @ dbos-support  → PostgreSQL frontend (tursopg / turso_pg)
├── dbos-rust/          elviskahoro/dbos-transact-rust     → DBOS Transact SDK (sqlx → Postgres protocol)
├── dbos-tursopg-integration/   Proof: dbos migrate + launch on embedded tursopg
└── warp/               Agent UI (wire DBOS in here for production)
```

**There is no separate Postgres or Turso server in production.** DBOS talks to a **Postgres-compatible backend**. Turso implements that backend as **embedded tursopg** (SQLite engine + PG SQL/PLpgSQL + optional pgwire).

**The dbos-rust fork does not import Turso.** Compatibility is: *Postgres behavior that DBOS needs* is implemented in the **Turso fork**. The SDK stays a normal Postgres client (`sqlx`).

## Runtime shape (embedded)

```mermaid
flowchart LR
  subgraph process["warp-agent process"]
    DBOS["dbos-rust DBOS"]
    SQLX["sqlx PgPool"]
    PGW["TursoPgServer loopback"]
    CORE["turso_pg / turso_core file DB"]
    DBOS --> SQLX --> PGW --> CORE
  end
```

Today’s **integration tests** use exactly this: `EmbeddedTursopg` starts `TursoPgServer` on `127.0.0.1:0`, DBOS connects with `postgresql://postgres@127.0.0.1:PORT/main?sslmode=disable`.

In-process **`turso_pg::Connection`** (no pgwire) is what Turso’s `dbos_compat` probes exercise; production glue may use pgwire + sqlx (as the E2E crate does) or a tighter bridge later.

## What “compatible” means

| Level | Command | Proves |
| --- | --- | --- |
| SQL probes | `./script/check_dbos_turso_compat.sh embedded` | Individual DBOS SQL/PLpgSQL features on `turso_pg` |
| **E2E (bar)** | `./script/check_dbos_turso_compat.sh e2e` | Full schema migrations + `DBOS::launch()` + workflow |
| Stock Postgres | `dbos-rust` Docker tests | SDK only — **not** tursopg |

**Always report E2E when answering “do the forks work together?”**

Skill: `.agents/skills/dbos-turso-compat-check/SKILL.md`

## E2E crate

Path: [`dbos-tursopg-integration/`](../dbos-tursopg-integration/)

- **Harness:** `dbos_tursopg_integration::EmbeddedTursopg`
- **Tests:** `tests/launch.rs`
  - `dbos_sysdb_migrates_on_embedded_tursopg`
  - `dbos_launch_runs_workflow_on_embedded_tursopg`

Standalone workspace (root `Cargo.toml` has `exclude = ["dbos-tursopg-integration"]`) so path deps to both subtrees work without conflicting with `gateway`.

```bash
cd dbos-tursopg-integration && cargo test
```

**Conductor VMs:** need `cargo` + **clang** (`sudo dnf install -y rust cargo clang-devel`) for `turso_pg_parser` bindgen.

## Where to fix things

| Failure | Likely owner |
| --- | --- |
| Single SQL construct (locks, notify, plpgsql) | `turso/postgres/` → extend `postgres/tests/integration/postgres/dbos_compat.rs` |
| Migration DDL | Turso fork; reproduce in E2E or `dbos-rust` migration SQL |
| sqlx/pgwire/listener | `turso/postgres/server/` or `dbos-tursopg-integration` |
| Warp product wiring | `warp/` (not covered by compat script) |

After Turso fixes, keep **`main`** and **`dbos-support`** aligned on `elviskahoro/turso` (`turso/AGENTS.md`).

## Subtree updates

```bash
git fetch tursofork dbos-support
git subtree pull --prefix=turso --squash tursofork dbos-support

git fetch dbosfork main
git subtree pull --prefix=dbos-rust --squash dbosfork main
```

Then: `./script/check_dbos_turso_compat.sh e2e`