#!/usr/bin/env bash
# Smoke: single-process warp-server (tursopg + DBOS + core + gateway).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="${HOME}/.cargo/bin:${PATH}"
cd "$ROOT"

TOKEN="${WARP_SERVER_TOKEN:-tok}"
export WARP_SERVER_TOKEN="$TOKEN"
export CORE_PORT=28081
export WARP_WS_PORT=28082
export PORT=28080
export WARP_DATA_DIR="${TMPDIR:-/tmp}/warp-embedded-smoke-$$"
rm -rf "$WARP_DATA_DIR"
mkdir -p "$WARP_DATA_DIR"

cleanup() {
  kill "$SRV_PID" 2>/dev/null || true
  rm -rf "$WARP_DATA_DIR"
}
trap cleanup EXIT

cargo build -q --manifest-path "$ROOT/server/Cargo.toml"

CORE_PORT=$CORE_PORT WARP_WS_PORT=$WARP_WS_PORT PORT=$PORT WARP_DATA_DIR=$WARP_DATA_DIR \
  cargo run -q --manifest-path "$ROOT/server/Cargo.toml" &
SRV_PID=$!

for _ in $(seq 1 80); do
  curl -sf "http://127.0.0.1:${PORT}/health" >/dev/null && break
  sleep 0.15
done
curl -sf "http://127.0.0.1:${PORT}/health" >/dev/null || {
  echo "warp-server health failed"
  exit 1
}

auth="Authorization: Bearer $TOKEN"
rid=$(curl -s -H "$auth" -X POST "http://127.0.0.1:${PORT}/api/v1/agent/run" \
  -d '{"prompt":"embedded-smoke"}' | sed -n 's/.*"run_id":"\([^"]*\)".*/\1/p')
[ -n "$rid" ] || { echo "no run_id"; exit 1; }

curl -s -H "$auth" "http://127.0.0.1:${PORT}/api/v1/agent/runs/$rid" | grep -q '"state":"QUEUED"'
sleep 1

# Durability: restart server against same WARP_DATA_DIR, run should still exist.
kill "$SRV_PID" 2>/dev/null || true
wait "$SRV_PID" 2>/dev/null || true

CORE_PORT=$CORE_PORT WARP_WS_PORT=$WARP_WS_PORT PORT=$PORT WARP_DATA_DIR=$WARP_DATA_DIR \
  cargo run -q --manifest-path "$ROOT/server/Cargo.toml" &
SRV_PID=$!
for _ in $(seq 1 80); do
  curl -sf "http://127.0.0.1:${PORT}/health" >/dev/null && break
  sleep 0.15
done

curl -s -H "$auth" "http://127.0.0.1:${PORT}/api/v1/agent/runs/$rid" | grep -q "$rid"

PORT=$PORT CORE_URL="http://127.0.0.1:${CORE_PORT}" WARP_WS_PORT=$WARP_WS_PORT \
  WARP_SERVER_TOKEN=$TOKEN ./script/smoke_graphql.sh

echo "smoke_warp_server_embedded: ok"