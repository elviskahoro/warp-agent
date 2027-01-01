#!/usr/bin/env bash
# Short Blaze gate before macOS cargo bundle (~minutes, not full sweep).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

export BLAZE_PREFER_VENDOR=1
export CI=true

# shellcheck source=script/install_blaze
source "$ROOT/script/install_blaze"
# shellcheck source=script/blaze_partial_ok.sh
source "$ROOT/script/blaze_partial_ok.sh"

echo "== blaze macOS preflight (before cargo bundle) =="
python3 script/test_blaze_setup.py
./script/blaze check crates/fuzzy_match
blaze_partial_ok warp_core ./script/blaze check crates/warp_core
blaze_partial_ok warpui ./script/blaze check crates/warpui
echo "==> ci_blaze_macos_preflight: ok"