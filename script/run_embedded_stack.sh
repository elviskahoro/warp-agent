#!/usr/bin/env bash
# Run the all-in-one embedded Warp server (tursopg + DBOS + GraphQL + agent API).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="${HOME}/.cargo/bin:${PATH}"
cd "$ROOT"

export WARP_SERVER_TOKEN="${WARP_SERVER_TOKEN:-dev-embedded-token}"
export WARP_DATA_DIR="${WARP_DATA_DIR:-$ROOT/.warp-data}"
export WARP_EMBEDDED=1
export SERVER_ROOT_URL="${SERVER_ROOT_URL:-http://127.0.0.1:${PORT:-8080}}"
export WS_SERVER_URL="${WS_SERVER_URL:-ws://127.0.0.1:${PORT:-8080}/graphql/v2}"
export SESSION_SHARING_SERVER_URL="${SESSION_SHARING_SERVER_URL:-ws://127.0.0.1:${WARP_WS_PORT:-8082}}"

mkdir -p "$WARP_DATA_DIR"
exec cargo run --manifest-path "$ROOT/server/Cargo.toml"