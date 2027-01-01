#!/usr/bin/env bash
# Depot / GHA: fast Blaze typecheck sweep (Linux). Runs in parallel with the
# macOS dmg job so most Rust regressions surface in minutes, not after a full
# cargo bundle. Partial ok on upstream aws-lc-sys / Metal / cynic limits.
#
# NOT the Warp build of record — warp-dagger-depot still requires build-warp-dmg.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

export BLAZE_PREFER_VENDOR=1
export CI=true

echo "== host =="
uname -a
if [[ "$(uname -s)" == "Linux" ]]; then
  if ! ./script/blaze_landlock_available; then
    echo "error: Linux CI requires Landlock for blaze (see /sys/kernel/security/lsm)" >&2
    cat /sys/kernel/security/lsm 2>/dev/null || true
    exit 1
  fi
  echo "probe: Landlock OK"
  if ! command -v gcc >/dev/null; then
    echo "Installing C toolchain for blaze build scripts (cc-rs in psm/ring)..."
    sudo apt-get update -qq
    sudo apt-get install -y -qq build-essential pkg-config perl libfontconfig1-dev libfreetype6-dev
  fi
elif ./script/blaze_landlock_available; then
  echo "probe: blaze OK on this host"
else
  echo "probe: non-Linux host without Landlock (unexpected for ci_blaze_depot)"
fi

# shellcheck source=script/install_blaze
source "$ROOT/script/install_blaze"
blaze --version

python3 script/test_blaze_setup.py
BLAZE_SKIP_SETUP=1 "$ROOT/script/blaze_warp_incremental.sh"

# shellcheck source=script/blaze_partial_ok.sh
source "$ROOT/script/blaze_partial_ok.sh"
echo "== graphql cynic probe (informational) =="
blaze_info_probe "graphql cynic" ./script/blaze check crates/graphql

echo "==> ci_blaze_depot: ok"