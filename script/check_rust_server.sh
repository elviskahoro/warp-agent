#!/usr/bin/env bash
# Bar for the all-Rust Warp server (core + gateway). No Mojo.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="${HOME}/.cargo/bin:${PATH}"
cd "$ROOT"
./script/smoke_rust_stack.sh
./script/smoke_warp_server_embedded.sh
cargo test -p warp-core -p warp-gateway --quiet
echo "==> check_rust_server: ok"