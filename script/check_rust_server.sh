#!/usr/bin/env bash
# Bar for the all-Rust Warp server (core + gateway). No Mojo.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="${HOME}/.cargo/bin:${PATH}"
cd "$ROOT"
./script/smoke_rust_stack.sh
./script/smoke_warp_server_embedded.sh
# Cargo tests always via Depot (AGENTS.md BUILD RULE) — never local cargo test.
echo "==> running warp-core + warp-gateway tests via Depot (warp-rust-tests)…"
depot ci run --workflow .depot/workflows/warp-rust-tests.yml --follow
echo "==> check_rust_server: ok"