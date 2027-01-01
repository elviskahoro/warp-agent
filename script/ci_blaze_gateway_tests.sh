#!/usr/bin/env bash
# Fast Blaze test pass for warp-gateway (Linux Depot). Cargo tests in ci_rust_tests.sh
# remain the proof for AGENTS.md; this job surfaces failures sooner when cache is warm.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

export BLAZE_PREFER_VENDOR=1
export CI=true

if [[ "$(uname -s)" == "Linux" ]]; then
  if ! ./script/blaze_landlock_available; then
    echo "error: Landlock required for blaze test on Linux CI" >&2
    exit 1
  fi
  if ! command -v gcc >/dev/null; then
    sudo apt-get update -qq
    sudo apt-get install -y -qq build-essential pkg-config perl
  fi
fi

source "$ROOT/script/install_blaze"
blaze --version
# shellcheck source=script/blaze_partial_ok.sh
source "$ROOT/script/blaze_partial_ok.sh"

echo "== blaze-gateway test gateway (partial ok) =="
blaze_partial_ok gateway-test ./script/blaze-gateway test gateway

echo "== blaze check warp-core (partial ok) =="
blaze_partial_ok warp-core "$ROOT/script/blaze_core" check core

echo "==> ci_blaze_gateway_tests: ok"