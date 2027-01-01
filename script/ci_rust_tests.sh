#!/usr/bin/env bash
# warp-core + warp-gateway cargo tests. Depot ONLY (see AGENTS.md BUILD RULE):
# run via the warp-rust-tests Depot workflow, never as proof from a local
# `cargo test`. Local runs are iteration only.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=script/ci_env.sh
source "$ROOT/script/ci_env.sh"
export PATH="${HOME}/.cargo/bin:${PATH}"
cd "$ROOT"
cargo test -p warp-core -p warp-gateway --quiet
echo "==> ci_rust_tests: ok"
