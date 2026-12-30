# DBOS-on-tursopg extended probe

Manual E2E harness for [bristol-ventures#136](https://github.com/SanhedrinTech/bristol-ventures/issues/136). Runs DBOS Transact (Rust) against a live `tursopg` server and prints one line per scenario (`FEATURE_OK` / `FEATURE_FAIL`).

## Prerequisites

1. Release `tursopg` built from this fork (`cargo build -p tursopg --release`).
2. Server listening on a fresh database file, for example:

   ```bash
   ./target/release/tursopg --server 127.0.0.1:5442 /path/to/dbos_probe.db
   ```

3. `DBOS_SYSTEM_DATABASE_URL` pointing at that server (PostgreSQL wire URL), for example:

   ```bash
   export DBOS_SYSTEM_DATABASE_URL='postgres://postgres@127.0.0.1:5442/main'
   ```

DBOS 0.7 needs Rust 1.97 or newer (`rustup toolchain install 1.99.0`).

## Run

```bash
# Polling path (default)
cargo run --release --manifest-path postgres/dbos_tursopg_probe/Cargo.toml

# LISTEN/NOTIFY path
PROBE_LISTEN=true cargo run --release --manifest-path postgres/dbos_tursopg_probe/Cargo.toml
```

Optional crash-recovery smoke (run twice with the same `DBOS_SYSTEM_DATABASE_URL`; first run exits mid-step):

```bash
PROBE_CRASH=1 cargo run --release --manifest-path postgres/dbos_tursopg_probe/Cargo.toml
PROBE_CRASH=1 cargo run --release --manifest-path postgres/dbos_tursopg_probe/Cargo.toml
# second run should print CRASH_RECOVERY_OK
```

Integration coverage for SQL shapes and wire protocol lives in `cargo test -p turso_pg_tests dbos_compat` and `cargo test -p turso_pg_server notify`.