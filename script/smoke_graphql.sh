#!/usr/bin/env bash
# GraphQL embedded-gateway coverage (all RootQuery/RootMutation fields + client-shaped ops).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="${HOME}/.cargo/bin:${PATH}"
cd "$ROOT"
cargo test -p warp-gateway graphql_smoke --quiet
cargo test -p warp-gateway sdl_defaults --quiet
echo "==> smoke_graphql: ok"