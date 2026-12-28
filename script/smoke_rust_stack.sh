#!/usr/bin/env bash
# Smoke test: warp-core + warp-gateway (no Mojo).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="${HOME}/.cargo/bin:${PATH}"
cd "$ROOT"

TOKEN="${WARP_SERVER_TOKEN:-tok}"
export WARP_SERVER_TOKEN="$TOKEN"
export CORE_PORT=18081
export WARP_WS_PORT=18082
export GATEWAY_PORT=18080
export CORE_URL="http://127.0.0.1:${CORE_PORT}"
export WARP_DATA_DIR="${TMPDIR:-/tmp}/warp-smoke-runs-$$"
rm -rf "$WARP_DATA_DIR"
mkdir -p "$WARP_DATA_DIR"

cleanup() {
  kill "$CORE_PID" "$GW_PID" 2>/dev/null || true
  rm -rf "$WARP_DATA_DIR"
}
trap cleanup EXIT

cargo build -q -p warp-core -p warp-gateway

CORE_PORT=$CORE_PORT WARP_WS_PORT=$WARP_WS_PORT \
  cargo run -q -p warp-core &
CORE_PID=$!
for _ in $(seq 1 50); do
  curl -sf "http://127.0.0.1:${CORE_PORT}/health" >/dev/null && break
  sleep 0.1
done

PORT=$GATEWAY_PORT CORE_URL=$CORE_URL WARP_WS_PORT=$WARP_WS_PORT \
  cargo run -q -p warp-gateway &
GW_PID=$!
for _ in $(seq 1 50); do
  curl -sf "http://127.0.0.1:${GATEWAY_PORT}/health" >/dev/null && break
  sleep 0.1
done

auth="Authorization: Bearer $TOKEN"
code=$(curl -s -o /dev/null -w '%{http_code}' -X POST "http://127.0.0.1:${GATEWAY_PORT}/api/v1/agent/run" -d '{}')
[ "$code" = "401" ] || { echo "expected 401 without auth, got $code"; exit 1; }

rid=$(curl -s -H "$auth" -X POST "http://127.0.0.1:${GATEWAY_PORT}/api/v1/agent/run" \
  -d '{"prompt":"smoke"}' | sed -n 's/.*"run_id":"\([^"]*\)".*/\1/p')
[ -n "$rid" ] || { echo "no run_id"; exit 1; }

curl -s -H "$auth" "http://127.0.0.1:${GATEWAY_PORT}/api/v1/agent/runs/$rid" | grep -q '"state":"QUEUED"'

unset CORE_URL
./script/test_gateway

echo "smoke_rust_stack: ok"