#!/usr/bin/env bash
# Depot macOS: Blaze typecheck in parallel with the dmg job (same sweep + app probe).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "error: ci_blaze_macos.sh requires macOS" >&2
  exit 1
fi

export BLAZE_PREFER_VENDOR=1
export CI=true

echo "== host =="
uname -a
# shellcheck source=script/install_blaze
source "$ROOT/script/install_blaze"
blaze --version

python3 script/test_blaze_setup.py
BLAZE_SKIP_SETUP=1 "$ROOT/script/blaze_warp_incremental_sweep.sh"

echo "== warp app crate (partial ok) =="
# shellcheck source=script/blaze_partial_ok.sh
source "$ROOT/script/blaze_partial_ok.sh"
blaze_partial_ok warp-app ./script/blaze check app

echo "== graphql cynic probe (informational) =="
blaze_info_probe "graphql cynic" ./script/blaze check crates/graphql

echo "==> ci_blaze_macos: ok"