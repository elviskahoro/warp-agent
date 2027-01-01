#!/usr/bin/env bash
# Warp Blaze crate sweep (repo root). Expects blaze on PATH.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
# shellcheck source=script/blaze_partial_ok.sh
source "$ROOT/script/blaze_partial_ok.sh"

echo "== blaze leaf crate (full) =="
./script/blaze check crates/fuzzy_match

echo "== blaze warp_core (partial ok) =="
blaze_partial_ok warp_core ./script/blaze check crates/warp_core

echo "== blaze gateway (partial ok) =="
blaze_partial_ok gateway ./script/blaze-gateway check gateway

echo "== blaze managed_secrets (partial ok) =="
blaze_partial_ok managed_secrets ./script/blaze check crates/managed_secrets

echo "== blaze warp_terminal (partial ok) =="
blaze_partial_ok warp_terminal ./script/blaze check crates/warp_terminal

echo "== blaze warpui (partial ok) =="
blaze_partial_ok warpui ./script/blaze check crates/warpui

echo "== blaze ai (partial ok) =="
blaze_partial_ok ai ./script/blaze check crates/ai

if [[ -f "$ROOT/agent/Cargo.toml" ]]; then
  echo "== blaze warp-agent-engine (partial ok) =="
  blaze_partial_ok warp-agent-engine ./script/blaze check ../agent
fi

for extra in "$@"; do
  echo "== blaze ${extra} (caller-requested) =="
  blaze_partial_ok "${extra}" ./script/blaze check "${extra}"
done