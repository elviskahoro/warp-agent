#!/usr/bin/env bash
# Run Warp OSS client against a local embedded warp-server.
# Start the server first: ./script/run_embedded_stack.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="${HOME}/.cargo/bin:${PATH}"

export WARP_EMBEDDED=1
export SERVER_ROOT_URL="${SERVER_ROOT_URL:-http://127.0.0.1:8080}"
export WS_SERVER_URL="${WS_SERVER_URL:-ws://127.0.0.1:8080/graphql/v2}"
export SESSION_SHARING_SERVER_URL="${SESSION_SHARING_SERVER_URL:-ws://127.0.0.1:8082}"
# Gateway auth: set WARP_SERVER_TOKEN on both server and client if using bearer APIs.

cd "$ROOT/warp"
exec ./script/run --features fast_dev "$@"