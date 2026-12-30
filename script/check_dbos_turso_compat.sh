#!/usr/bin/env bash
# Verify Turso fork (tursopg) compatibility with DBOS Transact (Rust).
# See .agents/skills/dbos-turso-compat-check/SKILL.md
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TURSO="$REPO_ROOT/turso"
LEVEL="${1:-embedded}"

usage() {
  cat <<'EOF'
Usage: ./script/check_dbos_turso_compat.sh [quick|embedded|e2e|standard|full]

  quick     In-process SQL probes only (turso_pg_tests dbos_compat)
  embedded  quick + DBOS PL/pgSQL shapes via turso_pg::Connection (default)
  e2e       embedded + dbos-rust migrate + launch on embedded tursopg (recommended bar)
  standard  e2e + pgwire LISTEN/NOTIFY smoke tests
  full      standard + dbos-rust sysdb listener test (Docker Postgres; SDK sanity)

Requires: cargo/rust in PATH (Amazon Linux: sudo dnf install -y rust cargo; clang for turso_pg_parser).
full also requires a working Docker daemon for dbos-rust testcontainers.

Exit 0 when every selected tier passes; non-zero on first failure.
EOF
}

case "$LEVEL" in
  quick | embedded | e2e | standard | full) ;;
  -h | --help | help)
    usage
    exit 0
    ;;
  *)
    echo "Unknown level: $LEVEL" >&2
    usage >&2
    exit 2
    ;;
esac

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo not found. Install Rust (e.g. sudo dnf install -y rust cargo) or rustup." >&2
  exit 127
fi

run_turso_tests() {
  local filter="$1"
  echo "==> turso: cargo test -p turso_pg_tests $filter"
  (cd "$TURSO" && cargo test -p turso_pg_tests $filter)
}

run_server_tests() {
  local filter="$1"
  echo "==> turso: cargo test -p turso_pg_server $filter"
  (cd "$TURSO" && cargo test -p turso_pg_server $filter)
}

run_dbos_tursopg_e2e() {
  echo "==> dbos-tursopg-integration: cargo test (migrate + launch on embedded tursopg)"
  (cd "$REPO_ROOT/dbos-tursopg-integration" && cargo test)
}

run_dbos_listener_test() {
  if ! command -v docker >/dev/null 2>&1; then
    echo "error: full tier needs Docker for dbos-rust testcontainers." >&2
    exit 127
  fi
  if ! docker info >/dev/null 2>&1; then
    echo "error: Docker daemon not reachable (docker info failed)." >&2
    exit 1
  fi
  echo "==> dbos-rust: cargo test --test sysdb a_listener_delivers_a_message_sooner_than_the_interval_allows"
  echo "    (uses stock Postgres in Docker — validates the SDK, not tursopg wire)"
  (cd "$REPO_ROOT/dbos-rust" && cargo test --all-features --test sysdb \
    a_listener_delivers_a_message_sooner_than_the_interval_allows)
}

echo "DBOS × Turso compatibility check (level=$LEVEL)"
echo "Repo: $REPO_ROOT"
echo

run_turso_tests dbos_compat

if [[ "$LEVEL" != "quick" ]]; then
  run_turso_tests plpgsql_dbos_enqueue_and_send_message
fi

if [[ "$LEVEL" == "e2e" || "$LEVEL" == "standard" || "$LEVEL" == "full" ]]; then
  run_dbos_tursopg_e2e
fi

if [[ "$LEVEL" == "standard" || "$LEVEL" == "full" ]]; then
  run_server_tests notify_reaches_a_listening_connection
  run_server_tests autocommit_simple_query_writes_persist_after_reconnect
fi

if [[ "$LEVEL" == "full" ]]; then
  run_dbos_listener_test
fi

echo
echo "OK: all checks for level=$LEVEL passed."