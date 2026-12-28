---
name: dbos-turso-compat-check
description: Verify elviskahoro dbos-rust + Turso (tursopg/dbos-support) in warp-agent. Use when asked if DBOS and Turso work together, embedded DBOS, fork compatibility, or after subtree pulls of turso/ or dbos-rust/. Default check is e2e (migrations + launch), not dbos-rust Docker tests.
---

# DBOS × Turso compatibility check

**Read first:** [`docs/dbos-turso-embedded.md`](../../../docs/dbos-turso-embedded.md) — architecture, diagram, where to fix failures.

## One-line answer for users

Run from repo root:

```bash
./script/check_dbos_turso_compat.sh e2e
```

Pass ⇒ **dbos-rust migrations and `launch()` work on embedded tursopg.** Fail ⇒ see tier that failed below.

## Fork roles (no Turso code inside dbos-rust)

| Path | Fork | Role |
| --- | --- | --- |
| `turso/` | `dbos-support` | Postgres-compatible **embedded** engine (`turso_pg`, `TursoPgServer`) |
| `dbos-rust/` | `elviskahoro/dbos-transact-rust` | DBOS SDK — **sqlx Postgres client** only |
| `dbos-tursopg-integration/` | in-repo | E2E: loopback pgwire + migrate + launch |

`dbos-rust/cargo test` with Docker Postgres validates the **upstream SDK**, not this Turso fork.

## Check tiers

```bash
./script/check_dbos_turso_compat.sh e2e   # recommended
```

| Level | What runs |
| --- | --- |
| `quick` | `turso_pg_tests` `dbos_compat` |
| `embedded` | `quick` + `plpgsql_dbos_enqueue_and_send_message` |
| **`e2e`** | **`embedded` + `dbos-tursopg-integration` (`cargo test`)** |
| `standard` | `e2e` + pgwire NOTIFY/autocommit smokes |
| `full` | `standard` + dbos sysdb test on Docker Postgres |

**Toolchain:** `cargo` on PATH; Conductor VMs: `sudo dnf install -y rust cargo clang-devel` (bindgen).

## Manual commands

```bash
# Turso SQL probes (in-process turso_pg)
cd turso && cargo test -p turso_pg_tests dbos_compat
cd turso && cargo test -p turso_pg_tests plpgsql_dbos_enqueue_and_send_message

# Fork E2E
cd dbos-tursopg-integration && cargo test
```

Reuse harness: `dbos_tursopg_integration::EmbeddedTursopg`.

## Report to the user

1. Verdict (working / not) and **highest tier run** (`e2e` preferred).
2. Failing test name + short error.
3. Owner: SQL → `turso/`; E2E/pgwire → `dbos-tursopg-integration` or `turso/postgres/server`; warp wiring → `warp/`.

## Related

- `AGENTS.md` — pointer + Blaze notes
- `turso/AGENTS.md` — DBOS on tursopg, branch policy
- `README.md` — subtree remotes