#!/usr/bin/env bash
# Fast local Blaze sweep for incremental Warp work (from repo root).
#
# Mirrors Depot ci_blaze_depot.sh / ci_blaze_macos.sh. NOT the build of record.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if [[ -z "${BLAZE_SKIP_SETUP:-}" ]]; then
  python3 script/test_blaze_setup.py
fi

exec "$ROOT/script/blaze_warp_incremental_sweep.sh" "$@"